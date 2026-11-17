import { describe, expect, it } from "vitest";
import { emit } from "./core-api";
import { tbafWithSourceMap } from "../src/core-node";
import fs from "node:fs";
import path from "node:path";
import { REPO_ROOT } from "./repo-root";

describe("enum values in emitted scripts", () => {
    it.each([
        ["enum E { A, B, C }", "E.C", "2"],
        ["enum E { A = 10, B, C }", "E.C", "12"],
        ["enum E { A = 200, B = 404 }", "E.B", "404"],
        ['enum E { A = "UP", B = "DOWN" }', "E.B", '"DOWN"'],
        ["export enum E { A = 0x10 }", "E.A", "16"],
        ["enum E { A = Missing() }", "E.A", "0"],
        ["const n = 3; enum E { A = n, B = A + 1 }", "E.B", "4"],
        ["enum E { A = -5, B }", "E.B", "-4"],
        ["enum E { A = 0b11 }", "E.A", "3"],
        ["enum E { A = 1_000 }", "E.A", "1000"],
        ["enum Empty {} const n = 7;", "n", "7"],
        ['const label = "enum of things";', "label", '"enum of things"'],
        ["declare enum E { MAGE = 0x300 }", "E.MAGE", "MAGE"],
        ["enum E { A = 1 } enum F { A = 2 }", "F.A", "2"],
    ])("resolves %s", (source, expression, expected) => {
        expect(emit("tbaf", `${source}\nif(True()){Probe(${expression});}`)).toContain(`Probe(${expected})`);
    });
    it.each(["enum E { A = 1.5 }", "enum E { A = 2147483648 }"])(
        "refuses an enum without integer or string values: %s",
        (source) => {
            expect(() => emit("tbaf", `${source}\nif(True()){Probe(E.A);}`)).toThrow(/integer|32 bits/);
        },
    );
    it("keeps imported declaration enum members as engine names", async () => {
        const file = path.join(REPO_ROOT, "transpilers/test/fixtures/iets-shape/main.tbaf");
        const text = fs.readFileSync(file, "utf8").replace('    Attack(nearest("ENEMY").id.length);\n', "");
        const result = await tbafWithSourceMap(file, text);
        expect(result.output).toContain("Polymorph(MAGE_MALE_HUMAN)");
        expect(result.output).not.toContain("Animate.MAGE_MALE_HUMAN");
    });
});
