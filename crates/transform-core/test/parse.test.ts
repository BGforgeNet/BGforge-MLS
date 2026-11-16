import { beforeAll, describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import {
    differential,
    loadModules,
    type PrepareRequest,
    type PrepareResult,
} from "../../../transpilers/test/oracle/differential";
import {
    baselineBundle,
    resolutionRequest,
    snapshotHost,
    type ResolutionCase,
} from "../../../transpilers/test/oracle/resolution";
import { syntaxRefusalLine } from "../../../transpilers/test/oracle/typescript";

interface Oracle {
    cases: {
        kind: string;
        file: string;
        source: string;
        result: { status: string };
        modules: { file: string; source: string }[];
    }[];
    syntax: { file: string; source: string; statements: { start: number; end: number }[]; diagnostics: unknown[] }[];
}
const oracle: Oracle = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
interface Exports {
    memory: { buffer: ArrayBuffer };
    alloc: (length: number) => number;
    dealloc: (ptr: number, length: number) => void;
    out_ptr: () => number;
    out_len: () => number;
    transform_prepare: (ptr: number, length: number) => number;
}
let core: Exports;
interface WasmGlobal {
    compile(bytes: Uint8Array): Promise<object>;
    Module: { imports(module: object): object[] };
    instantiate(module: object, imports: object): Promise<{ exports: object }>;
}
// Node supplies WebAssembly; this package deliberately uses no DOM library types.
const webAssembly = (globalThis as unknown as { WebAssembly: WasmGlobal }).WebAssembly;
function request(file: string, text: string): PrepareRequest {
    return {
        entry: { id: file, revision: "1", text },
        modules: [],
        resolutions: [],
        translation: { policy: "source" },
    };
}
function wasm(inputs: PrepareRequest[]): PrepareResult[] {
    const bytes = encoder.encode(JSON.stringify(inputs));
    const ptr = core.alloc(bytes.length);
    new Uint8Array(core.memory.buffer, ptr, bytes.length).set(bytes);
    try {
        const status = core.transform_prepare(ptr, bytes.length);
        const text = decoder.decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        expect(status, text).toBe(0);
        return JSON.parse(text) as PrepareResult[];
    } finally {
        core.dealloc(ptr, bytes.length);
    }
}
function native(inputs: PrepareRequest[]): PrepareResult[] {
    const executable = path.join(REPO_ROOT, "target/debug/examples/prepare");
    const child = spawnSync(executable, {
        input: JSON.stringify(inputs),
        encoding: "utf8",
        maxBuffer: 32 * 1024 * 1024,
        timeout: SPAWN_TIMEOUT_MS,
    });
    if (child.error) throw child.error;
    expect(child.status, child.stderr).toBe(0);
    return JSON.parse(child.stdout) as PrepareResult[];
}
beforeAll(async () => {
    const module = await webAssembly.compile(fs.readFileSync(path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm")));
    expect(webAssembly.Module.imports(module)).toEqual([]);
    const instance = await webAssembly.instantiate(module, {});
    core = instance.exports as unknown as Exports;
});

describe("portable transform parsing", () => {
    it("preserves indexed coordinates for a large generated source in native and wasm", () => {
        const source = Array.from({ length: 5000 }, (_, i) => `const v${i} = '\u{1F600}';\r\n`).join("");
        const inputs = [request("/src/large.td", source)];
        const result = native(inputs);
        expect(wasm(inputs)).toEqual(result);
        const first = result[0];
        if (!first || first.status !== "ready") throw new Error("Generated source was refused");
        expect(first.modules[0]?.statements.at(-1)?.start).toEqual({
            byte: new TextEncoder().encode(source.slice(0, source.lastIndexOf("const"))).length,
            line: 4999,
            column: 0,
        });
    });
    it("matches native and wasm on every frozen entry and compares original statement spans", async () => {
        const inputs = [
            ...oracle.syntax.map((item) => request(item.file, item.source)),
            ...oracle.cases.flatMap((item) => item.modules.map((module) => request(module.file, module.source))),
        ];
        const pair = await differential(
            inputs,
            async (input) => native(input),
            async (input) => wasm(input),
        );
        expect(pair.candidate).toEqual(pair.baseline);
        const failures = pair.candidate.flatMap((result, index) =>
            result.status === "refused" ? [{ file: inputs[index]?.entry.id, diagnostics: result.diagnostics }] : [],
        );
        expect(failures).toEqual([]);
        const observed = pair.candidate
            .slice(0, oracle.syntax.length)
            .flatMap((result, index) =>
                result.status !== "refused" ? [{ index, spans: result.modules[0]?.statements }] : [],
            );
        expect(observed.length).toBeGreaterThan(0);
        for (const item of observed) {
            const source = oracle.syntax[item.index];
            if (!source) throw new Error("Missing syntax oracle");
            const offsets = item.spans?.map((span) => ({
                start: decoder.decode(encoder.encode(source.source).slice(0, span.start.byte)).length,
                end: decoder.decode(encoder.encode(source.source).slice(0, span.end.byte)).length,
            }));
            expect(offsets, source.file).toEqual(source.statements);
        }
    });
    it("resumes through an asynchronous host using only snapshots, including cycles and unsaved entry", async () => {
        const input = request("/src/main.td", "import {n as value} from 'pkg'; export default value;");
        input.modules.push({ id: "/src/main.td", revision: "disk", text: "const = ;" });
        const graph = new Map([
            ["pkg", { id: "/pkg/index.ts", revision: "1", text: "export {n} from './value.tbaf';" }],
            [
                "./value.tbaf",
                { id: "/pkg/value.tbaf", revision: "1", text: "import '/src/main.td'; export enum n { VALUE = 0x10 }" },
            ],
            ["/src/main.td", input.entry],
        ]);
        const result = await loadModules(
            input,
            async (nextRequest) => {
                const response = wasm([nextRequest])[0];
                if (!response) throw new Error("Missing result");
                return response;
            },
            async (_importer, specifier) => await Promise.resolve(graph.get(specifier) ?? null),
        );
        expect(result.status).toBe("ready");
        if (result.status !== "ready") throw new Error(JSON.stringify(result));
        expect(result.modules.map((module) => module.source.id)).toEqual([
            "/src/main.td",
            "/pkg/index.ts",
            "/pkg/value.tbaf",
        ]);
        const complete = structuredClone(input);
        complete.modules = [...graph.values()];
        complete.resolutions = [
            { importer: "/src/main.td", specifier: "pkg", target: "/pkg/index.ts" },
            { importer: "/pkg/index.ts", specifier: "./value.tbaf", target: "/pkg/value.tbaf" },
            { importer: "/pkg/value.tbaf", specifier: "/src/main.td", target: "/src/main.td" },
        ];
        expect(native([complete])[0]).toEqual(result);
    });
    it("agrees on malformed, semantic and Unicode diagnostic coordinates", () => {
        const inputs = ["const = ;", "const a=1;\r\nconst a=2;", "const s='\u{1F600}';\r\nconst = ;"].map((source) =>
            request("/src/bad.td", source),
        );
        const results = wasm(inputs);
        expect(results).toEqual(native(inputs));
        expect(results.map((result) => result.status)).toEqual(["refused", "refused", "refused"]);
        const refusalLines = [0, 2].map((index) => {
            const input = inputs[index];
            const actual = results[index];
            if (!input || actual?.status !== "refused") throw new Error("Missing syntax refusal");
            return {
                actual: actual.diagnostics[0]?.span.start.line,
                expected: syntaxRefusalLine(input.entry.text),
            };
        });
        expect(refusalLines.map((item) => item.actual)).toEqual(refusalLines.map((item) => item.expected));
    });
});

const resolutionCases: ResolutionCase[] = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/resolution.json"), "utf8"),
);
describe("snapshot resolution", () => {
    for (const item of resolutionCases) {
        it(item.name, async () => {
            expect(await baselineBundle(REPO_ROOT, item)).toEqual(item.expected);
            const files = Object.fromEntries(
                Object.entries(item.files).map(([name, text]) => [`/graph/${name}`, text]),
            );
            const prepare = async (input: PrepareRequest): Promise<PrepareResult> => {
                const result = wasm([input])[0];
                if (!result) throw new Error("Missing result");
                return result;
            };
            const result = await loadModules(resolutionRequest(item), prepare, snapshotHost(files));
            expect(result.status).toBe(item.name === "missing relative import" ? "refused" : "ready");
        });
    }
});
