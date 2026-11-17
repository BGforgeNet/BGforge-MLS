import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { tbafWithSourceMap } from "../src/core-node";
import { REPO_ROOT } from "./repo-root";

describe("module line origins in emitted BAF", () => {
    it("traces local and imported actions to the exact authored lines", async () => {
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S6-origins-"));
        try {
            const file = path.join(directory, "main.tbaf");
            const helper = path.join(directory, "helper.ts");
            const source =
                'import {helper} from "./helper";\nfunction first(){Probe(111);}\nif(True()){first();helper();}\n';
            fs.writeFileSync(file, source);
            fs.writeFileSync(helper, "export function helper(){\n Probe(222);\n}\n");
            const result = await tbafWithSourceMap(file, source);
            const lines = result.output.split("\n");
            for (const [literal, expectedFile, expectedLine] of [
                ["111", file, 1],
                ["222", helper, 1],
            ] as const) {
                const index = lines.findIndex((line) => line.includes(`Probe(${literal})`));
                expect(index).toBeGreaterThanOrEqual(0);
                expect(result.sourceMap[index]).toEqual({ file: expectedFile, line: expectedLine });
                expect(fs.readFileSync(expectedFile, "utf8").split("\n")[expectedLine]).toContain(literal);
            }
            expect(result.sourceMap[0]).toBeUndefined();
        } finally {
            fs.rmSync(directory, { recursive: true });
        }
    });
});
