import { describe, expect, it, vi } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { defaultTransformCore } from "../../crates/transform-core/runtime";
import { transform } from "../../crates/transform-core/transform";
import { td, tbafWithSourceMap, TranspileError } from "../src/index";
import { REPO_ROOT } from "./repo-root";

vi.mock("esbuild-wasm", () => {
    throw new Error("The public transform API must not load the TS evaluator");
});

describe("public core adapters", () => {
    it("transpiles unsaved TD and TBAF buffers without an evaluator or output writes", async () => {
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S5A-api-"));
        try {
            const result = await td(
                path.join(directory, "hello.td"),
                'function hello() { say(tra(1)); exit(); }\nexport default begin("HELLO", [hello]);\n',
            );
            expect(result.output).toContain("SAY @1");
            expect(result.sourceMap.some((origin) => origin?.line === 0)).toBe(true);
            const baf = await tbafWithSourceMap(
                path.join(directory, "hello.tbaf"),
                "if (See(Player1)) { Attack(Player1); }",
            );
            expect(baf.output).toContain("Attack(Player1)");
            expect(fs.readdirSync(directory)).toEqual([]);
        } finally {
            fs.rmSync(directory, { recursive: true });
        }
    });
    it("resolves package conditions and extensionless declarations from the importing directory", async () => {
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S5A-api-"));
        try {
            fs.mkdirSync(path.join(directory, "node_modules/values"), { recursive: true });
            fs.writeFileSync(
                path.join(directory, "node_modules/values/package.json"),
                '{"exports":{".":{"import":"./index.ts","default":"./missing.ts"}}}',
            );
            fs.writeFileSync(path.join(directory, "node_modules/values/index.ts"), "export const ID = 4;");
            fs.writeFileSync(
                path.join(directory, "engine.d.ts"),
                "export declare function See(object: unknown): boolean; export declare const Player1: unknown;",
            );
            const tdResult = await td(
                path.join(directory, "hello.td"),
                'import { ID } from "values";\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin("HELLO", [hello]);',
            );
            expect(tdResult.output).toContain("SAY @4");
            const baf = await tbafWithSourceMap(
                path.join(directory, "hello.tbaf"),
                'import { See, Player1 } from "./engine";\nif (See(Player1)) { Attack(Player1); }',
            );
            expect(baf.output).toContain("See(Player1)");
        } finally {
            fs.rmSync(directory, { recursive: true });
        }
    });
    it("reports missing modules as positioned TranspileErrors", async () => {
        await expect(
            td(
                "/virtual/hello.td",
                'import { ID } from "./missing";\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin("HELLO", [hello]);',
            ),
        ).rejects.toMatchObject({
            name: "TranspileError",
            message: "Cannot resolve import './missing'",
            location: { file: "/virtual/hello.td", line: 1 },
        });
        await expect(td("/virtual/hello.td", "alterTrans('HELLO', 1);")).rejects.toBeInstanceOf(TranspileError);
    });
    it("loads an unsaved imported snapshot with virtual identities and never asks the host to write", async () => {
        const load = vi.fn(async () => ({
            id: "memory:/mod/text.ts",
            revision: "unsaved",
            text: "export const ID = 9;",
        }));
        const result = await transform(
            defaultTransformCore(),
            "td",
            {
                entry: {
                    id: "memory:/mod/hello.td",
                    revision: "buffer",
                    text: 'import { ID } from "./text";\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin("HELLO", [hello]);',
                },
                modules: [],
                resolutions: [],
                translation: { policy: "source" },
            },
            load,
        );
        expect(load).toHaveBeenCalledExactlyOnceWith("memory:/mod/hello.td", "./text");
        expect(result.output).toContain("SAY @9");
        expect(result.sourceMap).toContainEqual({ file: "memory:/mod/hello.td", line: 1 });
    });
});
