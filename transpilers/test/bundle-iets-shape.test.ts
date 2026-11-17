import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { tbafWithSourceMap } from "../src/core-node";
import { REPO_ROOT } from "./repo-root";
const root = path.join(REPO_ROOT, "transpilers/test/fixtures/iets-shape");
describe("declarations beside runtime module values", () => {
    it("resolves runtime helpers and engine declarations without emitting their implementation", async () => {
        const file = path.join(root, "main.tbaf");
        const text = fs.readFileSync(file, "utf8").replace('    Attack(nearest("ENEMY").id.length);\n', "");
        const result = await tbafWithSourceMap(file, text);
        expect(result.output).toContain("See(Player1)");
        expect(result.output).toContain("Attack(Player1)");
        expect(result.output).toContain("Polymorph(MAGE_MALE_HUMAN)");
        expect(result.output).not.toContain("class");
        expect(result.output).not.toContain("declare");
        expect(result.sourceMap.filter(Boolean).length).toBeGreaterThan(0);
        for (const origin of result.sourceMap) {
            if (!origin) continue;
            expect(fs.existsSync(origin.file)).toBe(true);
            expect(origin.line).toBeLessThan(fs.readFileSync(origin.file, "utf8").split("\n").length);
        }
    });
    it("refuses a runtime class construction with its dependency source location", async () => {
        const file = path.join(root, "main.tbaf");
        await expect(tbafWithSourceMap(file, fs.readFileSync(file, "utf8"))).rejects.toMatchObject({
            message: "NewExpression has no compile-time value",
            location: { file: path.join(root, "lib.ts"), line: 19 },
        });
    });
    it("drops an unused module including its top-level side effects", async () => {
        const file = path.join(root, "unused-import.tbaf");
        const result = await tbafWithSourceMap(file, fs.readFileSync(file, "utf8"));
        expect(result.output).toContain("See(Player1)");
        expect(result.output).not.toContain("39321");
        expect(result.output).not.toContain("0x9999");
        expect(result.output).not.toContain("neverCalled");
    });
});
