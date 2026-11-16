import ts from "typescript";
import {
    TransformWorker,
    createWorkspaceFileSystem,
    transformWorkspace,
    writeArtifacts,
} from "../../../src/transform/index";
import { modelFromD, type DialogModel } from "@bgforge/shared/dialog-model";
import { renameState } from "@bgforge/shared/dialog-edit-ops";
import { applyTDDialogEdits } from "@bgforge/shared/dialog-td-edit";
import type { Snapshot, TransformKind, TransformRequest } from "../../../src/transform/protocol";

declare const TS_LIBRARIES: Record<string, string>;
const status = document.querySelector<HTMLOutputElement>("#status")!;
const output = document.querySelector<HTMLPreElement>("#output")!;
const source = document.querySelector<HTMLTextAreaElement>("#source")!;
const results: string[] = [];
function check(condition: unknown, label: string, detail?: unknown): asserts condition {
    if (!condition) throw new Error(`${label}${detail === undefined ? "" : `: ${JSON.stringify(detail)}`}`);
    results.push(label);
    output.textContent = results.slice(-18).join("\n");
}
const worker = new TransformWorker(new Worker("/worker.mjs", { type: "module" }));
const wasmResponse = await fetch("/core.wasm");
const ready = worker.initialize(await wasmResponse.arrayBuffer());
source.value =
    'import { line } from "./lib";\r\nfunction start() { say(line); exit(); }\r\nbegin("BROWSER", [start]);\r\n';
const entry = (): Snapshot => ({ id: "mod://workspace/main.td", revision: "buffer", text: source.value });
const files = createWorkspaceFileSystem({
    readFile: async (file) => (file === "mod://workspace/lib.ts" ? 'export const line = "disk";' : undefined),
    openDocuments: () => [
        { id: "mod://workspace/lib.ts", revision: "unsaved", text: 'export const line = "unsaved";' },
    ],
});
const step = worker.transform.bind(worker);
let latest = await ready.then(() => transformWorkspace(step, files, "td", entry()));

async function compile(): Promise<void> {
    status.value = "running";
    check(!("process" in globalThis) && !("require" in globalThis), "Node globals unavailable");
    latest = await transformWorkspace(step, files, "td", entry());
    check(latest.status === "success", "TD compiled from virtual URI");
    const text = new TextDecoder().decode(Uint8Array.from(latest.artifacts[0]?.bytes ?? []));
    check(text.includes("~unsaved~") && !text.includes("~disk~"), "Unsaved imported buffer wins");
    const parsed = await worker.parseTD(source.value);
    const model: DialogModel = { ...modelFromD(parsed), sourceLang: "td", editable: true };
    const edited = structuredClone(model);
    const state = edited.roots.flatMap((root) => root.states).find((item) => item.id === "start");
    check(state, "Source dialog state parsed in worker");
    renameState(edited, state, "greeting");
    source.value = applyTDDialogEdits(source.value, edited, model);
    check(source.value.includes("function greeting()"), "Source dialog edit preserves TD source");
    latest = await transformWorkspace(step, files, "td", entry());
    check(latest.status === "success", "Edited TD recompiles");
    const tbaf = await transformWorkspace(step, files, "tbaf", {
        id: "mod://workspace/main.tbaf",
        revision: "buffer",
        text: "if (True()) { Attack(7); }",
    });
    check(tbaf.status === "success", "TBAF compiles without Node");
    if (tbaf.status === "success") {
        check(
            new TextDecoder().decode(Uint8Array.from(tbaf.artifacts[0]?.bytes ?? [])).includes("Attack(7)"),
            "TBAF output bytes retained",
        );
    }
    await authoring();
    await workerFailures();
    await corpus();
    status.value = "passed";
}
async function workerFailures(): Promise<void> {
    const uninitialized = new TransformWorker(new Worker("/worker.mjs", { type: "module" }));
    try {
        let failure: unknown;
        try {
            await uninitialized.parseTD("begin('D', []);");
        } catch (error) {
            failure = error;
        }
        check(
            failure instanceof Error && failure.message.includes("not initialized"),
            "Uninitialized worker errors reach the host",
        );
        failure = undefined;
        try {
            await uninitialized.initialize(new ArrayBuffer(0));
        } catch (error) {
            failure = error;
        }
        check(failure instanceof Error, "Invalid wasm initialization errors reach the host");
    } finally {
        uninitialized.dispose();
    }
    const disposed = new TransformWorker(new Worker("/worker.mjs", { type: "module" }));
    const pending = disposed.parseTD("");
    disposed.dispose();
    let rejected: unknown;
    try {
        await pending;
    } catch (error) {
        rejected = error;
    }
    check(
        rejected instanceof Error && rejected.message.includes("disposed"),
        "Disposal rejects pending worker requests",
    );
}
async function save(): Promise<void> {
    if (latest.status !== "success") throw new Error("No output to save");
    try {
        await writeArtifacts(latest, async () => {
            throw new Error("Read-only workspace");
        });
        throw new Error("Write unexpectedly succeeded");
    } catch (error) {
        check(
            error instanceof Error && error.message === "Read-only workspace",
            "Read-only output failure is explicit",
        );
        status.value = "read-only";
    }
}
async function authoring(): Promise<void> {
    const pluginUrl = "/plugin.mjs";
    // This module is the built browser package entry served by the harness.
    const plugin: { default(modules: { typescript: typeof ts }): ts.server.PluginModule } = await import(pluginUrl);
    check(typeof plugin.default === "function", "Browser package exports an ESM default initializer");
    const text = 'const localName = 1;\nsay(tlkForced(1, "hello"));\n';
    const texts = new Map([
        ["/workspace/dialog.td", text],
        ["/workspace/ordinary.ts", ""],
        ...Object.entries(TS_LIBRARIES),
    ]);
    const host: ts.LanguageServiceHost = {
        getCompilationSettings: () => ({ allowNonTsExtensions: true, strict: true, module: ts.ModuleKind.ESNext }),
        getScriptFileNames: () => ["/workspace/dialog.td", "/workspace/ordinary.ts"],
        getScriptVersion: () => "1",
        getScriptSnapshot: (name) => {
            const value = texts.get(name);
            return value === undefined ? undefined : ts.ScriptSnapshot.fromString(value);
        },
        getCurrentDirectory: () => "/workspace",
        getDefaultLibFileName: () => "/lib.es2020.d.ts",
        fileExists: (name) => texts.has(name),
        readFile: (name) => texts.get(name),
    };
    const languageService = ts.createLanguageService(host);
    // The browser initializer uses the public host and service, without a tsserver process.
    const info = { languageService, languageServiceHost: host } as ts.server.PluginCreateInfo;
    const service = plugin.default({ typescript: ts }).create(info);
    try {
        const hover = ts.displayPartsToString(service.getQuickInfoAtPosition("/workspace/dialog.td", 22)?.displayParts);
        check(hover.includes("say"), "TD hover uses embedded declarations");
        check(
            service.getSignatureHelpItems("/workspace/dialog.td", 25, undefined)?.items.length,
            "TD signatures use embedded declarations",
        );
        const names =
            service
                .getCompletionsAtPosition("/workspace/dialog.td", text.length, undefined)
                ?.entries.map((item) => item.name) ?? [];
        check(
            names.includes("localName") && names.includes("say") && !names.includes("Promise"),
            "Completion filtering preserves local names",
        );
        const ordinary =
            service
                .getCompletionsAtPosition("/workspace/ordinary.ts", 0, undefined)
                ?.entries.map((item) => item.name) ?? [];
        check(!ordinary.includes("say"), "TD globals filtered in ordinary TypeScript");
        check(
            host.getCompilationSettings().strict && host.getCompilationSettings().module === ts.ModuleKind.ESNext,
            "Project compiler settings preserved",
        );
        check(
            service.getSemanticDiagnostics("/workspace/dialog.td").length === 0,
            "TD types work without filesystem access",
        );
    } finally {
        service.dispose();
    }
}
interface OracleCase {
    kind: TransformKind;
    file: string;
    source: string;
    modules: { file: string; source: string }[];
    options: { translation: TransformRequest["translation"] };
    result: {
        status: string;
        output?: string;
        message?: string;
        location?: { file: string; line?: number };
        warnings?: { message: string; line: number; columnStart: number; columnEnd: number }[];
        sourceMap?: ({ file: string; line: number } | null)[];
    };
}
interface Corpus {
    cases: OracleCase[];
    dependencies: { file: string; source: string }[];
}
function uri(file: string): string {
    return `mod://corpus${file}`;
}
async function corpus(): Promise<void> {
    const response = await fetch("/oracle.json");
    const data: Corpus = await response.json();
    let count = 0;
    for (const item of data.cases.filter((candidate) => candidate.kind === "td" || candidate.kind === "tbaf")) {
        const texts = new Map([...data.dependencies, ...item.modules].map((file) => [uri(file.file), file.source]));
        const workspace = createWorkspaceFileSystem({
            readFile: async (id) => texts.get(id),
            openDocuments: () => [],
            resolveModule: async (importer, specifier) => {
                if (specifier.startsWith(".")) {
                    const stem = new URL(specifier, importer).href;
                    const candidates = /\.(?:ts|td|tbaf)$/.test(stem)
                        ? [stem]
                        : [`${stem}.d.ts`, `${stem}.ts`, `${stem}.tbaf`, `${stem}/index.ts`];
                    return candidates.find((candidate) => texts.has(candidate)) ?? null;
                }
                const parts = specifier.split("/");
                const name = parts.slice(0, specifier.startsWith("@") ? 2 : 1).join("/");
                const manifest = [...texts.entries()].find(
                    ([id]) =>
                        id.endsWith(`/node_modules/${name}/package.json`) &&
                        importer.startsWith(id.split("/node_modules/")[0] ?? "!"),
                );
                if (!manifest) return null;
                const parsed: { exports: Record<string, string> } = JSON.parse(manifest[1]);
                const tail = specifier.slice(name.length);
                const target = parsed.exports[tail ? `.${tail}` : "."];
                return target ? new URL(target, manifest[0]).href : null;
            },
        });
        // Each oracle case has its own snapshots, options and outputs.
        // eslint-disable-next-line no-await-in-loop
        const result = await transformWorkspace(
            step,
            workspace,
            item.kind,
            { id: uri(item.file), revision: "oracle", text: item.source },
            item.options.translation,
        );
        check(result.status === item.result.status, `${item.kind} oracle ${count}: status`, {
            file: item.file,
            result,
        });
        if (result.status === "success") {
            const bytes = new TextEncoder().encode(item.result.output ?? "");
            check(
                JSON.stringify(result.artifacts[0]?.bytes) === JSON.stringify([...bytes]),
                `${item.kind} oracle ${count}: output bytes`,
            );
            const warnings = result.warnings.map((warning) => ({
                message: warning.message,
                line: warning.span.start.line + 1,
                columnStart: warning.span.start.column,
                columnEnd: warning.span.end.column,
            }));
            check(
                JSON.stringify(warnings) === JSON.stringify(item.result.warnings ?? []),
                `${item.kind} oracle ${count}: warnings`,
            );
            const origins = result.provenance.map((origin) =>
                origin.source
                    ? { file: origin.source.file.slice("mod://corpus".length), line: origin.source.span.start.line }
                    : null,
            );
            check(
                JSON.stringify(origins) === JSON.stringify(item.result.sourceMap ?? []),
                `${item.kind} oracle ${count}: provenance`,
            );
        } else {
            check(result.diagnostics[0]?.message === item.result.message, `${item.kind} oracle ${count}: refusal`);
            const diagnostic = result.diagnostics[0];
            const location = {
                file: diagnostic?.file.slice("mod://corpus".length),
                ...(diagnostic?.unmapped ? {} : { line: (diagnostic?.span.start.line ?? -1) + 1 }),
            };
            check(
                JSON.stringify(location) === JSON.stringify(item.result.location),
                `${item.kind} oracle ${count}: refusal location`,
            );
        }
        count++;
    }
    check(count === 194, "All 194 frozen TD and TBAF captures match through the browser host");
}
function run(action: () => Promise<void>): void {
    void action().catch((error: unknown) => {
        status.value = "failed";
        output.textContent = error instanceof Error ? (error.stack ?? error.message) : String(error);
    });
}
document.querySelector("#compile")!.addEventListener("click", () => run(compile));
document.querySelector("#save")!.addEventListener("click", () => run(save));
window.addEventListener("pagehide", () => worker.dispose());
status.value = "ready";
