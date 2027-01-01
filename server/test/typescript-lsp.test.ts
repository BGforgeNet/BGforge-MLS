import { spawn } from "node:child_process";
import { once } from "node:events";
import { cp, mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { expect, it } from "vitest";
import {
    createProtocolConnection,
    StreamMessageReader,
    StreamMessageWriter,
    DiagnosticSeverity,
    type CompletionList,
    type Diagnostic,
    type Hover,
    type Location,
    type PublishDiagnosticsParams,
} from "vscode-languageserver/node";

const root = path.resolve(import.meta.dirname, "../..");

it("serves TD and TSSL through the standalone TypeScript launcher", async ({ onTestFinished }) => {
    await mkdir(path.join(root, "tmp"), { recursive: true });
    const dir = await mkdtemp(path.join(root, "tmp", "typescript-lsp-"));
    onTestFinished(() => rm(dir, { recursive: true, force: true }));

    // tsserver needs the same package name and directory layout as a standalone install.
    const installed = path.join(dir, "node_modules", "@bgforge", "mls-server");
    const out = path.join(installed, "out");
    await mkdir(out, { recursive: true });
    await Promise.all([
        ...["typescript-server.js", "td-plugin.js", "tssl-plugin.js", "td-runtime.d.ts"].map((file) =>
            cp(path.join(root, "server", "out", file), path.join(out, file)),
        ),
        cp(path.join(root, "server", "package.json"), path.join(installed, "package.json")),
        symlink(path.join(root, "server", "node_modules"), path.join(installed, "node_modules"), "junction"),
    ]);

    const child = spawn(process.execPath, [path.join(out, "typescript-server.js"), "--stdio"], {
        cwd: dir,
        stdio: "pipe",
    });
    let stderr = "";
    child.stderr.setEncoding("utf8").on("data", (chunk: string) => {
        stderr += chunk;
    });

    const connection = createProtocolConnection(
        new StreamMessageReader(child.stdout),
        new StreamMessageWriter(child.stdin),
    );
    const diagnostics = new Map<string, Diagnostic[]>();
    connection.onNotification("textDocument/publishDiagnostics", (params: PublishDiagnosticsParams) => {
        diagnostics.set(params.uri, params.diagnostics);
    });
    connection.listen();

    async function openDocument(name: string, text: string) {
        const file = path.join(dir, name);
        const uri = pathToFileURL(file).href;
        await writeFile(file, text);
        await connection.sendNotification("textDocument/didOpen", {
            textDocument: { uri, languageId: "typescript", version: 1, text },
        });
        return { uri };
    }

    try {
        await once(child, "spawn");
        await connection.sendRequest("initialize", {
            processId: process.pid,
            rootUri: pathToFileURL(dir).href,
            capabilities: { textDocument: { publishDiagnostics: {} } },
        });
        await connection.sendNotification("initialized", {});

        const source = 'export default begin("TDPROBE", Start);\nfunction Start() {\n    say("hello");\n}\n';
        const dialog = await openDocument("dialog.td", source);
        const position = { line: 2, character: 5 };
        const hover = await connection.sendRequest<Hover>("textDocument/hover", { textDocument: dialog, position });
        expect(JSON.stringify(hover)).toContain("say(...text: DialogText[]): void");
        const definition = await connection.sendRequest<Location[]>("textDocument/definition", {
            textDocument: dialog,
            position,
        });
        expect(definition[0]?.uri).toMatch(/td-runtime\.d\.ts$/);
        await connection.sendNotification("textDocument/didChange", {
            textDocument: { ...dialog, version: 2 },
            contentChanges: [{ text: source.replace('say("hello")', "say(true)") }],
        });
        await expect
            .poll(() => diagnostics.get(dialog.uri), { timeout: 20000 })
            .toEqual(
                expect.arrayContaining([
                    expect.objectContaining({
                        code: 2345,
                        message: "Argument of type 'boolean' is not assignable to parameter of type 'DialogText'.",
                    }),
                ]),
            );

        const ordinary = await openDocument("ordinary.ts", "sa");
        const completions = await connection.sendRequest<CompletionList>("textDocument/completion", {
            textDocument: ordinary,
            position: { line: 0, character: 2 },
        });
        const labels = completions.items.map((item) => item.label);
        expect(labels).toContain("parseInt");
        expect(labels).not.toContain("say");
        expect(labels).not.toContain("begin");
        expect(labels).not.toContain("reply");

        const plainTs = await openDocument("own-symbol.ts", "export function say() {}\nsa\n");
        const plainCompletions = await connection.sendRequest<CompletionList>("textDocument/completion", {
            textDocument: plainTs,
            position: { line: 1, character: 2 },
        });
        expect(plainCompletions.items.map((item) => item.label)).toContain("say");

        const script = await openDocument(
            "script.tssl",
            "function start() {}\nfunction ratio(n: number) { return n / 2; }\n" +
                "type int = number;\nfunction half(n: int) { return n / 2; }",
        );
        const tsslHover = await connection.sendRequest<Hover>("textDocument/hover", {
            textDocument: script,
            position: { line: 0, character: 10 },
        });
        expect(JSON.stringify(tsslHover)).toContain("Called by the engine");
        await expect
            .poll(() => diagnostics.get(script.uri), { timeout: 20000 })
            .toEqual(
                expect.arrayContaining([
                    expect.objectContaining({
                        code: 91001,
                        severity: DiagnosticSeverity.Warning,
                        message: expect.stringContaining("Division may truncate in Fallout SSL"),
                    }),
                ]),
            );
        // The int contract clears the warning on the last line through the editor plugin too.
        expect(
            diagnostics
                .get(script.uri)
                ?.filter((diagnostic) => diagnostic.code === 91001)
                .map((diagnostic) => diagnostic.range.start.line),
        ).toEqual([1]);

        await connection.sendRequest("shutdown");
        const exited = once(child, "exit");
        const exit = JSON.stringify({ jsonrpc: "2.0", method: "exit" });
        child.stdin.end(`Content-Length: ${Buffer.byteLength(exit)}\r\n\r\n${exit}`);
        await expect(exited).resolves.toEqual([0, null]);
        expect(stderr).toBe("");
    } finally {
        connection.dispose();
        if (child.pid && child.exitCode === null && child.signalCode === null) {
            const exited = once(child, "exit");
            child.kill();
            await exited;
        }
    }
}, 60000);
