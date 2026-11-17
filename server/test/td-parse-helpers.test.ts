import { describe, expect, it } from "vitest";
import { emit } from "../../transpilers/test/core-api";

describe("TD call arguments at the core boundary", () => {
    it("reads string and reference arguments", () => {
        expect(emit("td", 'function s(){say("bar");reply(tra(42)).exit();} begin("D",[s]);')).toContain("++ @42 EXIT");
    });
    it("refuses an absent dialog argument", () => {
        expect(() => emit("td", "begin();")).toThrow("begin() requires at least 2 arguments");
    });
    it("refuses an absent state-list argument", () => {
        expect(() => emit("td", 'begin("D");')).toThrow("begin() requires at least 2 arguments");
    });
    it("refuses an absent reply argument", () => {
        expect(() => emit("td", 'function s(){reply();} begin("D",[s]);')).toThrow(/reply/);
    });
});
