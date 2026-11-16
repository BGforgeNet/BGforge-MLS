import { beforeAll, describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { getSharedProject } from "../../../transpilers/common/shared-project";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { Scope, checkDeclarationKinds, declareStatements } from "../../../transpilers/common/compile-time-eval";
import { TranspileError } from "../../../transpilers/common/transpile-error";
import { transpileWithSourceMap } from "../../../transpilers/tbaf/src/index";
import type { PrepareRequest, PrepareResult, Span } from "../../../transpilers/test/oracle/differential";

interface Refusal {
    code: string;
    message: string;
    file: string;
    span: Span;
    unmapped?: boolean;
}
type Result =
    | { status: "pending"; imports: { importer: string; specifier: string }[] }
    | { status: "refused"; diagnostics: Refusal[] }
    | {
          status: "success";
          artifacts: { bytes: number[] }[];
          warnings: unknown[];
          provenance: { source: { file: string; span: Span } | null }[];
      }
    | { status: "value"; value: unknown };
interface Core {
    memory: { buffer: ArrayBuffer };
    alloc(length: number): number;
    dealloc(pointer: number, length: number): void;
    out_ptr(): number;
    out_len(): number;
    transform_tbaf(pointer: number, length: number): number;
    transform_evaluate(pointer: number, length: number): number;
}
interface Oracle {
    cases: {
        kind: string;
        file: string;
        source: string;
        result: unknown;
        modules: { file: string; source: string }[];
        options: { translation: PrepareRequest["translation"] };
    }[];
    syntax: { file: string; source: string; diagnostics: unknown[] }[];
}
const oracle: Oracle = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
let core: Core;
// Node supplies WebAssembly; this project's library types deliberately exclude DOM declarations.
const wasmApi = (
    globalThis as unknown as {
        WebAssembly: {
            compile(bytes: Uint8Array): Promise<object>;
            instantiate(module: object, imports: object): Promise<{ exports: object }>;
            Module: { imports(module: object): object[] };
        };
    }
).WebAssembly;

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
function wasm(name: "transform_tbaf" | "transform_evaluate", inputs: unknown[]): Result[] {
    const bytes = encoder.encode(JSON.stringify(inputs));
    const pointer = core.alloc(bytes.length);
    new Uint8Array(core.memory.buffer, pointer, bytes.length).set(bytes);
    try {
        const status = core[name](pointer, bytes.length);
        const text = decoder.decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        expect(status, text).toBe(0);
        return JSON.parse(text) as Result[];
    } finally {
        core.dealloc(pointer, bytes.length);
    }
}
function request(file: string, text: string): PrepareRequest {
    return {
        entry: { id: file, text, revision: "buffer" },
        modules: [],
        resolutions: [],
        translation: { policy: "source" },
    };
}
function normalized(result: Result): unknown {
    if (result.status === "success")
        return {
            status: "success",
            output: decoder.decode(Uint8Array.from(result.artifacts[0]?.bytes ?? [])),
            sourceMap: result.provenance.map((origin) =>
                origin.source ? { file: origin.source.file, line: origin.source.span.start.line } : null,
            ),
        };
    if (result.status === "refused") {
        const first = result.diagnostics[0];
        if (!first) throw new Error("Refusal has no diagnostic");
        return {
            status: "refused",
            message: first.message,
            location: { file: first.file, line: first.unmapped ? undefined : first.span.start.line + 1 },
        };
    }
    return result;
}
/** Maps and function closures have a stable value shape without serializing AST objects or scope identities. */
function valueShape(value: unknown): unknown {
    if (value === null || typeof value !== "object") return value;
    if (value instanceof Map) return [...value].map(([name, item]) => [name, valueShape(item)]);
    if (Array.isArray(value)) return value.map((item) => valueShape(item));
    if ("kind" in value && value.kind === "function" && "name" in value) return { kind: "function", name: value.name };
    return Object.fromEntries(
        Object.entries(value)
            .filter(([, item]) => item !== undefined)
            .map(([name, item]) => [name, valueShape(item)]),
    );
}
function graphs(inputs: PrepareRequest[], supplied = new Map<string, string>()): PrepareRequest[] {
    for (let round = 0; round < 1025; round++) {
        const results = native<PrepareResult>("prepare", inputs);
        let pending = false;
        for (const [index, result] of results.entries()) {
            if (result.status !== "pending") continue;
            pending = true;
            const input = inputs[index];
            if (!input) throw new Error("Missing graph input");
            for (const item of result.imports) {
                let target: string | null = null;
                const stem = path.posix.resolve(path.posix.dirname(item.importer), item.specifier);
                const candidates = path.posix.extname(item.specifier)
                    ? [stem]
                    : [`${stem}.d.ts`, `${stem}.ts`, `${stem}/index.ts`];
                for (const id of candidates) {
                    const physical = id.startsWith("/fixture/")
                        ? path.join(REPO_ROOT, id.slice("/fixture/".length))
                        : undefined;
                    const text =
                        supplied.get(id) ??
                        (physical && fs.existsSync(physical) && fs.statSync(physical).isFile()
                            ? fs.readFileSync(physical, "utf8")
                            : undefined);
                    if (text === undefined) continue;
                    target = id;
                    if (!input.modules.some((m) => m.id === id)) input.modules.push({ id, revision: "1", text });
                    break;
                }
                input.resolutions.push({ importer: item.importer, specifier: item.specifier, target });
            }
        }
        if (!pending) return inputs;
    }
    throw new Error("Graph resolution did not converge");
}
beforeAll(async () => {
    const module = await wasmApi.compile(fs.readFileSync(path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm")));
    expect(wasmApi.Module.imports(module)).toEqual([]);
    // Raw module exports have no generated binding types. The ABI is checked by every transport comparison.
    const instance = await wasmApi.instantiate(module, {});
    core = instance.exports as unknown as Core;
    expect(typeof core.transform_tbaf).toBe("function");
    expect(typeof core.transform_evaluate).toBe("function");
});

describe("portable compile-time transforms", () => {
    it("finishes the native JSON transports when the output pipe closes", async () => {
        const outcomes = await Promise.all(
            ["prepare", "evaluate", "tbaf", "td"].map(async (name) => {
                const executable = path.join(REPO_ROOT, "target/debug/examples", name);
                fs.accessSync(executable, fs.constants.X_OK);
                const child = spawn(executable, { stdio: "pipe", timeout: SPAWN_TIMEOUT_MS });
                let stderr = "";
                child.stderr.on("data", (data: Buffer) => {
                    stderr += data.toString();
                });
                const exited = once(child, "exit");
                const closed = once(child.stdout, "close");
                child.stdout.destroy();
                try {
                    await closed;
                    child.stdin.end("[]");
                    const result: unknown[] = await exited;
                    return { name, code: result[0], stderr };
                } finally {
                    if (child.exitCode === null && child.signalCode === null) {
                        child.kill();
                        await exited;
                    }
                }
            }),
        );
        expect(
            outcomes.map((outcome) => outcome.code),
            JSON.stringify(outcomes),
        ).toEqual([0, 0, 0, 0]);
    });
    it("preserves imported helper bindings, enum kinds and bounded expansion", async () => {
        const cases = [
            { entry: "if (True()) { DisplayStringHead(Myself, `line one\nline two`); }", files: {} },
            {
                entry: 'export\n*\nfrom "./lib";\nif (True()) { Attack(0x10); }',
                files: { "lib.ts": "export const n = 3;" },
            },
            {
                entry: 'import {Hidden} from "./lib"; if (True()) { Attack(Hidden); }',
                files: { "lib.ts": "export class Hidden {}" },
            },
            {
                entry: 'import {n} from "./lib"; if (True()) { Attack(n); }',
                files: { "lib.ts": "class Hidden {} export const n = 3;" },
            },
            { entry: "export class Hidden {} if (True()) { Attack(1); }", files: {} },
            { entry: "'use strict'; if (True()) { Attack(1); }", files: {} },
            { entry: "function value() { 'use strict'; return 1; } if (True()) { Attack(value()); }", files: {} },
            { entry: "function hit() { 'use strict'; Attack(1); } if (True()) { hit(); }", files: {} },
            { entry: "export default function hit() { Attack(1); } if (True()) { hit(); }", files: {} },
            {
                entry: 'import {n} from "./node_modules/pkg/index"; if (True()) { Attack(n); }',
                files: { "node_modules/pkg/index.ts": "let n = 3; export {n};" },
            },
            {
                entry: `if ((${Array.from({ length: 12 }, (_, i) => `A(${i})`).join(" && ")}) || (${Array.from({ length: 12 }, (_, i) => `B(${i})`).join(" && ")})) { Attack(Myself); }`,
                files: {},
            },
            { entry: "const a = {n:1}; if (True()) { Attack(a?.n); }", files: {} },
            { entry: "if (OR(...[1, See(Myself)])) { Attack(Myself); }", files: {} },
            { entry: "if (True()) { for (const [a = 9] of [[1]]) { Attack(a); } }", files: {} },
            {
                entry: 'import {hit} from "./one"; if (True()) { hit(); }',
                files: {
                    "one.ts": 'export * from "./two";',
                    "two.ts": 'export * from "./lib";',
                    "lib.ts": "export function hit() { Attack(1); }",
                },
            },
            {
                entry: 'import {n} from "./one"; if (True()) { Attack(n); }',
                files: { "one.ts": 'export const n = 3; export * from "./lib";', "lib.ts": "export const n = 42;" },
            },
            {
                entry: "const VALUE = 3; enum E { A = VALUE, B = A + 1 } if (True()) { Attack(E.A); Attack(E.B); }",
                files: {},
            },
            { entry: "enum E { A = 1.5, B = 2147483648 } if (false) { Attack(E.A); }", files: {} },
            { entry: "enum E { A = Unknown() } if (True()) { Attack(E.A); }", files: {} },
            { entry: "enum E { A = 0xFFFFFFFF } if (True()) { Attack(E.A); }", files: {} },
            {
                entry: 'const unused = 0; import {n} from "./lib"; if (True()) { Attack(n); }',
                files: { "lib.ts": "export const n = 3;" },
            },
            { entry: "/*\nimport ignored\n*/\nif (True()) { Attack(0x10); }", files: {} },
            { entry: "const n = 1; export {n}; if (True()) { Attack(n); }", files: {} },
            {
                entry: 'import {hit as strike} from "./lib"; const n = 99; if (True()) { strike(2); }',
                files: { "lib.ts": "const n = 3; export function hit(a, b = a + n) { Attack(b); }" },
            },
            {
                entry: 'import * as ns from "./lib"; if (True()) { ns.hit(ns.n); }',
                files: {
                    "lib.ts":
                        "export const n = 3; export const unused = new Missing(); export function hit(n) { Attack(n); }",
                },
            },
            {
                entry: 'import hit from "./barrel"; if (True()) { hit(); }',
                files: {
                    "barrel.ts": 'export {hit as default} from "./lib";',
                    "lib.ts": "export function hit() { Attack(0x10); }",
                },
            },
            {
                entry: 'import {Animate as A, See as Visible, Player1 as P} from "./engine"; if (Visible(P)) { Attack(A.MAGE); }',
                files: {
                    "engine.d.ts":
                        "export declare enum Animate { MAGE = 0x300 } export declare function See(p: number): boolean; export declare const Player1: number;",
                },
            },
            {
                entry: 'import {E} from "./lib"; if (True()) { Attack(E.Hex); Attack(E.Name); }',
                files: { "lib.ts": 'export enum E { Hex = 0x10, Name = "WIZARD_SHIELD" }' },
            },
            { entry: "enum E { Hex = 0x10 } if (True()) { Attack(E.Hex); }", files: {} },
            {
                entry: `if (True()) { for (const n of [${Array.from({ length: 1001 }, (_, i) => i).join(",")}]) { Attack(n); } }`,
                files: {},
            },
            {
                entry: '/** @tra\n  spell-name.msg */\r\nconst n = "\u{1F600}".length;\r\nif (True()) { DisplayString(n, tlk(3)); }\r\n',
                files: {},
            },
        ];
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S2-imports-"));
        try {
            const supplied = new Map<string, string>();
            const inputs = cases.map((item, index) => {
                const root = path.join(directory, String(index));
                fs.mkdirSync(root);
                const entry = path.join(root, "main.tbaf");
                supplied.set(entry, item.entry);
                fs.writeFileSync(entry, item.entry);
                for (const [file, text] of Object.entries(item.files)) {
                    if (text === undefined) throw new Error("Missing graph source");
                    const target = path.join(root, file);
                    fs.mkdirSync(path.dirname(target), { recursive: true });
                    supplied.set(target, text);
                    fs.writeFileSync(target, text);
                }
                return request(entry, item.entry);
            });
            graphs(inputs, supplied);
            const results = native<Result>("tbaf", inputs);
            const expected: unknown[] = [];
            for (const input of inputs) {
                try {
                    // Each call uses the comparison's initialize-once bundler and shared source project.
                    // eslint-disable-next-line no-await-in-loop
                    const baseline = await transpileWithSourceMap(input.entry.id, input.entry.text);
                    expected.push({
                        status: "success",
                        output: baseline.output,
                        sourceMap: baseline.sourceMap.map((s) => s ?? null),
                    });
                } catch (error) {
                    if (!(error instanceof TranspileError)) throw error;
                    expected.push({
                        status: "refused",
                        message: error.message,
                        location: { file: error.location.file, line: error.location.line },
                    });
                }
            }
            expect(results.map((result) => normalized(result))).toEqual(expected);
            expect(wasm("transform_tbaf", inputs)).toEqual(results);
        } finally {
            fs.rmSync(directory, { recursive: true, force: true });
        }
    });
    it("returns bounded recursion refusals in native and wasm", () => {
        const inputs = [
            "function f() { return f(); } const result = f();",
            "function f() { return 1 + f(); } const result = f();",
            "function f(n) { return n === 0 ? 1 : f(n - 1); } const result = f(20);",
        ].map((text) => ({ source: request("/virtual/value.td", text).entry, binding: "result" }));
        const results = native<Result>("evaluate", inputs);
        expect(wasm("transform_evaluate", inputs)).toEqual(results);
        expect(results.map((r) => r.status)).toEqual(["refused", "refused", "value"]);
        const tbaf = [
            request("/virtual/recur.tbaf", "function f() { f(); } if (True()) { f(); }"),
            request("/virtual/recur.tbaf", "function f() { return f(); } if (f()) { Attack(Myself); }"),
        ];
        const transformed = native<Result>("tbaf", tbaf);
        expect(wasm("transform_tbaf", tbaf)).toEqual(transformed);
        expect(transformed.map((r) => r.status)).toEqual(["refused", "refused"]);
    });
    it("resumes an asynchronous snapshot host and preserves an unsaved entry and tag policy", async () => {
        const input = request("/src/main.tbaf", 'import {hit} from "./lib";\nif (True()) { hit(); }');
        input.modules.push({ id: input.entry.id, revision: "disk", text: "const = ;" });
        const pending = native<Result>("tbaf", [input]);
        expect(wasm("transform_tbaf", [input])).toEqual(pending);
        expect(pending[0]?.status).toBe("pending");
        await Promise.resolve();
        input.modules.push({ id: "/src/lib.ts", revision: "1", text: "export function hit() { Attack(5); }" });
        input.resolutions.push({ importer: input.entry.id, specifier: "./lib", target: "/src/lib.ts" });
        const ready = native<Result>("tbaf", [input]);
        expect(wasm("transform_tbaf", [input])).toEqual(ready);
        const first = ready[0];
        if (!first || first.status !== "success") throw new Error("Loaded graph was refused");
        expect(decoder.decode(Uint8Array.from(first.artifacts[0]?.bytes ?? []))).toContain("Attack(5)");
        const tags = [null, "new.msg"].map((tag) => ({
            ...request("/src/main.tbaf", "/** @tra old.tra */\nif (True()) { Attack(1); }"),
            translation: { policy: "override" as const, tag },
        }));
        const tagged = native<Result>("tbaf", tags);
        expect(wasm("transform_tbaf", tags)).toEqual(tagged);
        const headers = tagged.map((result) =>
            result.status === "success"
                ? decoder.decode(Uint8Array.from(result.artifacts[0]?.bytes ?? [])).split("\n")[0]
                : undefined,
        );
        expect(headers).toEqual([
            "/* Do not edit. This file is generated from main.tbaf. Make your changes there and regenerate this file. */",
            "/** @tra new.msg */",
        ]);
    });
    it("matches every frozen TBAF byte, refusal and line origin in native and wasm", () => {
        const cases = oracle.cases.filter((item) => item.kind === "tbaf");
        const supplied = new Map(cases.flatMap((item) => item.modules.map((m) => [m.file, m.source] as const)));
        const inputs = graphs(
            cases.map((item) => ({ ...request(item.file, item.source), translation: item.options.translation })),
            supplied,
        );
        const results = native<Result>("tbaf", inputs);
        expect(wasm("transform_tbaf", inputs)).toEqual(results);
        expect(results.flatMap((result) => (result.status === "success" ? result.warnings : []))).toEqual([]);
        expect(results.map((result) => normalized(result))).toEqual(cases.map((item) => item.result));
        expect(cases).toHaveLength(60);
    });
    it("matches captured shared evaluator inputs used by TD", () => {
        const project = getSharedProject();
        const inputs: { source: PrepareRequest["entry"]; binding: string }[] = [];
        const expected: unknown[] = [];
        const seen = new Set<string>();
        const refusals = [
            "const result = typeof missing;",
            "const result = void 0;",
            "const a = {}; const result = delete a.n;",
            "const n = 0; const result = n++;",
            "const n = 0; const result = ++n;",
            "const n = 0; const result = n = 1;",
            "const result = 1 ?? 2;",
            "const result = undefined ?? 1;",
            "const result = (1, 2);",
            "const result = this;",
            "const result = import.meta;",
            "const result = import('x');",
            "const result = tag`x`;",
            "const result = { get n() { return 1; } };",
        ];
        for (const item of [
            ...oracle.syntax,
            ...refusals.map((source) => ({ file: "/virtual/value.td", source, diagnostics: [] })),
        ]) {
            if (item.diagnostics.length || seen.has(item.source)) continue;
            seen.add(item.source);
            const file = project.createSourceFile(`/value${inputs.length}.ts`, item.source, { overwrite: true });
            if (!file.getVariableDeclaration("result")) continue;
            inputs.push({ source: { id: "/virtual/value.td", revision: "1", text: item.source }, binding: "result" });
            try {
                checkDeclarationKinds(file);
                const scope = new Scope();
                declareStatements(scope, file.getStatements());
                expected.push({ status: "value", value: valueShape(scope.lookup("result", file)) });
            } catch (error) {
                if (!(error instanceof TranspileError)) throw error;
                expected.push({
                    status: "refused",
                    message: error.message,
                    location: { file: "/virtual/value.td", line: error.location.line },
                });
            }
        }
        const results = native<Result>("evaluate", inputs);
        expect(wasm("transform_evaluate", inputs)).toEqual(results);
        // Both transports use JSON, which serializes negative zero as zero. Literal text stays unchanged.
        // oxlint-disable-next-line unicorn/prefer-structured-clone -- JSON encoding defines the transport's numeric domain.
        const transportedExpected: unknown = JSON.parse(JSON.stringify(expected));
        expect(results.map((result) => valueShape(normalized(result)))).toEqual(transportedExpected);
        expect(inputs.length).toBeGreaterThan(20);
    });
    it("matches every repository TBAF file through the live comparison implementation", async () => {
        const missingImports: { baselineMessage: string; code: string | undefined; file: string | undefined }[] = [];
        const samples = "server/test/tbaf/samples";
        const files = [
            ...fs
                .readdirSync(path.join(REPO_ROOT, samples))
                .filter((f) => f.endsWith(".tbaf"))
                .map((f) => `${samples}/${f}`),
            ...[
                "constant-folding/script",
                "number-literals/script",
                "iets-runtime/main",
                "iets-shape/main",
                "iets-shape/unused-import",
                "unresolved-import/bare-package",
            ].map((f) => `transpilers/test/fixtures/${f}.tbaf`),
        ];
        const inputs = graphs(
            files.map((file) => request(`/fixture/${file}`, fs.readFileSync(path.join(REPO_ROOT, file), "utf8"))),
        );
        const results = native<Result>("tbaf", inputs);
        expect(wasm("transform_tbaf", inputs)).toEqual(results);
        for (const [index, file] of files.entries()) {
            const result = results[index];
            if (!result) throw new Error("Missing TBAF result");
            const entry = path.join(REPO_ROOT, file);
            let expected: unknown;
            try {
                // The comparison uses an initialize-once bundler; its first calls must be serialized.
                // eslint-disable-next-line no-await-in-loop
                const baseline = await transpileWithSourceMap(entry, fs.readFileSync(entry, "utf8"));
                expected = {
                    status: "success",
                    output: baseline.output,
                    sourceMap: baseline.sourceMap.map((origin) =>
                        origin ? { ...origin, file: origin.file.replace(REPO_ROOT, "/fixture") } : null,
                    ),
                };
            } catch (error) {
                if (!(error instanceof TranspileError)) throw error;
                if (file.includes("unresolved-import")) {
                    if (result.status !== "refused") throw new Error("Missing import was accepted", { cause: error });
                    missingImports.push({
                        baselineMessage: error.message,
                        code: result.diagnostics[0]?.code,
                        file: result.diagnostics[0]?.file,
                    });
                    continue;
                }
                expected = {
                    status: "refused",
                    message: error.message,
                    location: {
                        file: error.location.file?.replace(REPO_ROOT, "/fixture"),
                        line: error.location.line,
                    },
                };
            }
            expect(normalized(result), file).toEqual(expected);
        }
        expect(missingImports).toEqual([
            {
                baselineMessage: expect.stringContaining('Could not resolve "@bgforge/no-such-package-exists"'),
                code: "missing-module",
                file: "/fixture/transpilers/test/fixtures/unresolved-import/bare-package.tbaf",
            },
        ]);
    });
});
