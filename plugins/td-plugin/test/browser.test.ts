import { describe, expect, it } from "vitest";
import ts from "typescript";
import init from "../src/browser";

function project(files: Map<string, string>, settings: ts.CompilerOptions = {}) {
    const host: ts.LanguageServiceHost = {
        getCompilationSettings: () => ({ allowNonTsExtensions: true, ...settings }),
        getScriptFileNames: () => [...files.keys()],
        getScriptVersion: () => "1",
        getScriptSnapshot: (file) => {
            const text = files.get(file);
            return text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
        },
        getCurrentDirectory: () => "/workspace",
        getDefaultLibFileName: () => "/lib.es2020.d.ts",
        fileExists: (file) => files.has(file),
        readFile: (file) => files.get(file),
    };
    const languageService = ts.createLanguageService(host);
    // The plugin only needs the public language-service host and service; no tsserver project is required.
    const info = { languageService, languageServiceHost: host } as ts.server.PluginCreateInfo;
    return { host, service: init({ typescript: ts }).create(info) };
}

describe("browser TD plugin", () => {
    it("serves embedded declarations through host snapshots and preserves project options", () => {
        const files = new Map([["/workspace/dialog.td", 'say(tlkForced(1, "hello"));']]);
        const { host, service } = project(files, { strict: true, module: ts.ModuleKind.ESNext });
        const names = host.getScriptFileNames();
        const runtime = names.find((name) => name.endsWith("td-runtime.d.ts"));
        expect(runtime).toBeDefined();
        expect(host.fileExists?.(runtime!)).toBe(true);
        expect(host.readFile?.(runtime!)).toContain("declare function say");
        expect(host.getScriptVersion(runtime!)).toBe("1");
        expect(host.fileExists?.("/missing.ts")).toBe(false);
        expect(host.readFile?.("/workspace/dialog.td")).toBe(files.get("/workspace/dialog.td"));
        expect(host.getScriptSnapshot(runtime!)?.getText(0, 100)).toContain("TD");
        expect(host.getCompilationSettings()).toMatchObject({ strict: true, module: ts.ModuleKind.ESNext });
        expect(
            ts.displayPartsToString(service.getQuickInfoAtPosition("/workspace/dialog.td", 1)?.displayParts),
        ).toContain("say");
        const signature = service.getSignatureHelpItems("/workspace/dialog.td", 4, undefined);
        expect(signature?.items.length).toBeGreaterThan(0);
        expect(service.getSemanticDiagnostics("/workspace/dialog.td")).toEqual([]);
        service.dispose();
    });

    it("filters globals while keeping local names and hides TD declarations in ordinary files", () => {
        const files = new Map([
            ["/workspace/dialog.td", "const localName = 1;\n"],
            ["/workspace/ordinary.ts", ""],
            ["/lib.es2020.d.ts", "interface Array<T> {}\ndeclare var Promise: {};"],
        ]);
        const { service } = project(files);
        const td = service
            .getCompletionsAtPosition("/workspace/dialog.td", 21, undefined)
            ?.entries.map((entry) => entry.name);
        expect(td).toContain("localName");
        expect(td).toContain("say");
        expect(td).not.toContain("Promise");
        const ordinary = service
            .getCompletionsAtPosition("/workspace/ordinary.ts", 0, undefined)
            ?.entries.map((entry) => entry.name);
        expect(ordinary).not.toContain("say");
        expect(ordinary).toContain("localName");
        service.dispose();
    });

    it("does not override projects with no TD files", () => {
        const { host, service } = project(new Map([["/workspace/main.ts", ""]]), { target: ts.ScriptTarget.ESNext });
        expect(host.getScriptFileNames()).toEqual(["/workspace/main.ts"]);
        expect(host.getCompilationSettings().target).toBe(ts.ScriptTarget.ESNext);
        service.dispose();
    });
});

it("passes through missing completions inside string literals", () => {
    const { service } = project(new Map([["/workspace/dialog.td", 'const text = "hello";']]));
    try {
        expect(service.getCompletionsAtPosition("/workspace/dialog.td", 15, undefined)).toBeUndefined();
    } finally {
        service.dispose();
    }
});
