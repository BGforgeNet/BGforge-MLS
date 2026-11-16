import { beforeAll, describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import type { PrepareRequest, PrepareResult, Span } from "../../../transpilers/test/oracle/differential";

interface Warning {
    message: string;
    line: number;
    columnStart: number;
    columnEnd: number;
}
interface Diagnostic {
    message: string;
    file: string;
    span: Span;
    unmapped?: boolean;
}
type Result =
    | { status: "pending"; imports: { importer: string; specifier: string }[] }
    | { status: "refused"; diagnostics: Diagnostic[] }
    | {
          status: "success";
          artifacts: { bytes: number[] }[];
          warnings: Diagnostic[];
          provenance: { source: { file: string; span: Span } | null }[];
      };
interface FrozenResult {
    status: string;
    output?: string;
    warnings?: Warning[];
    sourceMap?: unknown[];
    message?: string;
    location?: { file: string; line?: number };
}
interface Case {
    kind: string;
    file: string;
    source: string;
    sha256: string;
    modules: { file: string; source: string }[];
    options: { translation: PrepareRequest["translation"] };
    result: FrozenResult;
}
interface Oracle {
    cases: Case[];
    dependencies: { file: string; source: string }[];
    corpus: { file: string; sha256: string; group: string }[];
}
const oracle: Oracle = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
);
const cases = oracle.cases.filter((item) => item.kind === "td");
const encoder = new TextEncoder();
const decoder = new TextDecoder();
function native<T>(name: string, inputs: unknown[]): T[] {
    const child = spawnSync(path.join(REPO_ROOT, "target/debug/examples", name), {
        input: JSON.stringify(inputs),
        encoding: "utf8",
        maxBuffer: 32 * 1024 * 1024,
        timeout: SPAWN_TIMEOUT_MS,
    });
    if (child.error) throw child.error;
    expect(child.status, child.stderr).toBe(0);
    return JSON.parse(child.stdout) as T[];
}
function graphs(): PrepareRequest[] {
    const files = new Map(
        [...oracle.dependencies, ...cases.flatMap((item) => item.modules)].map((item) => [item.file, item.source]),
    );
    const inputs: PrepareRequest[] = cases.map((item) => ({
        entry: { id: item.file, revision: "buffer", text: item.source },
        modules: [],
        resolutions: [],
        translation: item.options.translation,
    }));
    for (let round = 0; round < 1025; round++) {
        const results = native<PrepareResult>("prepare", inputs);
        let pending = false;
        for (const [index, result] of results.entries()) {
            if (result.status !== "pending") continue;
            pending = true;
            const input = inputs[index];
            if (!input) throw new Error("Missing input");
            for (const item of result.imports) {
                let candidates: string[] = [];
                if (item.specifier.startsWith(".")) {
                    const stem = path.posix.resolve(path.posix.dirname(item.importer), item.specifier);
                    candidates = /\.(?:ts|td|tbaf)$/.test(item.specifier)
                        ? [stem]
                        : [`${stem}.d.ts`, `${stem}.ts`, `${stem}.tbaf`, `${stem}/index.ts`];
                } else {
                    const parts = item.specifier.split("/");
                    const packageName = parts.slice(0, item.specifier.startsWith("@") ? 2 : 1).join("/");
                    const manifest = oracle.dependencies.find(
                        (m) =>
                            m.file.endsWith(`/node_modules/${packageName}/package.json`) &&
                            item.importer.startsWith(m.file.split("/node_modules/")[0] ?? "!"),
                    );
                    if (manifest) {
                        const data = JSON.parse(manifest.source) as { exports: Record<string, string> };
                        const subpath = item.specifier.slice(packageName.length);
                        const target = data.exports[subpath ? `.${subpath}` : "."];
                        if (target) candidates = [path.posix.resolve(path.posix.dirname(manifest.file), target)];
                    }
                }
                let target: string | null = null;
                for (const id of candidates) {
                    const physical = id.startsWith("/fixture/")
                        ? path.join(REPO_ROOT, id.slice("/fixture/".length))
                        : undefined;
                    const source =
                        files.get(id) ??
                        (physical && fs.existsSync(physical) && fs.statSync(physical).isFile()
                            ? fs.readFileSync(physical, "utf8")
                            : undefined);
                    if (source === undefined) continue;
                    target = id;
                    if (!input.modules.some((m) => m.id === id))
                        input.modules.push({ id, revision: "1", text: source });
                    break;
                }
                input.resolutions.push({ importer: item.importer, specifier: item.specifier, target });
            }
        }
        if (!pending) return inputs;
    }
    throw new Error("Snapshot graph did not converge");
}
interface Core {
    memory: { buffer: ArrayBuffer };
    alloc(length: number): number;
    dealloc(pointer: number, length: number): void;
    out_ptr(): number;
    out_len(): number;
    transform_td(pointer: number, length: number): number;
}
let results: Result[];
let wasmResults: Result[];
function shape(result: Result | undefined): FrozenResult {
    if (!result) throw new Error("Missing result");
    if (result.status === "success")
        return { status: result.status, output: decoder.decode(Uint8Array.from(result.artifacts[0]?.bytes ?? [])) };
    if (result.status === "pending") throw new Error(JSON.stringify(result));
    const first = result.diagnostics[0];
    return {
        status: result.status,
        message: first?.message,
        location: { file: first?.file ?? "", ...(first?.unmapped ? {} : { line: (first?.span.start.line ?? -1) + 1 }) },
    };
}
function expectedShape(result: FrozenResult): FrozenResult {
    return result.status === "success"
        ? { status: result.status, output: result.output }
        : { status: result.status, message: result.message, location: result.location };
}
function success(result: Result | undefined): Extract<Result, { status: "success" }> {
    if (!result || result.status !== "success") throw new Error(JSON.stringify(result));
    return result;
}
beforeAll(async () => {
    const inputs = graphs();
    results = native<Result>("td", inputs);
    const api = (
        globalThis as unknown as {
            WebAssembly: {
                compile(bytes: Uint8Array): Promise<object>;
                instantiate(module: object, imports: object): Promise<{ exports: object }>;
                Module: { imports(module: object): object[] };
            };
        }
    ).WebAssembly;
    const module = await api.compile(fs.readFileSync(path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm")));
    expect(api.Module.imports(module)).toEqual([]);
    const instance = await api.instantiate(module, {});
    const core = instance.exports as unknown as Core;
    expect(typeof core.transform_td).toBe("function");
    const bytes = encoder.encode(JSON.stringify(inputs));
    const pointer = core.alloc(bytes.length);
    new Uint8Array(core.memory.buffer, pointer, bytes.length).set(bytes);
    try {
        const status = core.transform_td(pointer, bytes.length);
        const text = decoder.decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        expect(status, text).toBe(0);
        wasmResults = JSON.parse(text) as Result[];
    } finally {
        core.dealloc(pointer, bytes.length);
    }
});
describe("portable TD dialog lowering", () => {
    it("agrees between native and wasm for the complete frozen corpus", () => {
        expect(wasmResults).toEqual(results);
        expect(cases).toHaveLength(134);
    });
    it("accounts for all 24 distinct TD contents and nine real D goldens", () => {
        const corpus = oracle.corpus.filter((item) => !item.group.startsWith("sibling/"));
        expect(new Set(corpus.map((item) => item.sha256)).size).toBe(24);
        const real = corpus.filter((item) => item.file.startsWith("/fixture/external/"));
        expect(real).toHaveLength(9);
        for (const item of corpus) {
            expect(
                cases.some((c) => c.file === item.file),
                item.file,
            ).toBe(true);
        }
        for (const item of real) {
            const index = cases.findIndex((c) => c.file === item.file);
            const result = results[index];
            if (!result || result.status !== "success") throw new Error(JSON.stringify(result));
            const golden = fs.readFileSync(
                path.join(REPO_ROOT, item.file.slice("/fixture/".length)).replace(/\.td$/, ".d"),
            );
            expect(Buffer.from(result.artifacts[0]?.bytes ?? []), item.file).toEqual(golden);
        }
    });
    it.each(cases.map((item, index) => ({ item, index, name: `${index}: ${item.file}` })))(
        "matches D bytes and refusal shape: $name",
        ({ item, index }) => {
            expect(shape(results[index]), item.source).toEqual(expectedShape(item.result));
        },
    );
    it.each(
        cases
            .map((item, index) => ({ item, index, name: `${index}: ${item.file}` }))
            .filter(({ item }) => item.result.status === "success"),
    )("matches warnings and provenance separately: $name", ({ item, index }) => {
        const result = success(results[index]);
        const warnings = result.warnings.map((w) => ({
            message: w.message,
            line: w.span.start.line + 1,
            columnStart: w.span.start.column,
            columnEnd: w.span.end.column,
        }));
        expect(warnings, item.source).toEqual(item.result.warnings);
        expect(
            result.provenance.map((p) => (p.source ? { file: p.source.file, line: p.source.span.start.line } : null)),
            item.source,
        ).toEqual(item.result.sourceMap);
    });
});
