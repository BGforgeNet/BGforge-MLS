import { describe, expect, it, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { stripCommentsTra, validateFormatting } from "../src/format-utils";

describe("TRA comparison boundary", () => {
    it("shares one read per compared text across content and comment views", () => {
        const core = defaultCore();
        const read = vi.spyOn(core, "textRead");
        const before = "@928132 = ~a b~ // before\n";
        const after = "@928132=~a b~ // before\n";
        try {
            expect(validateFormatting(before, after, stripCommentsTra)).toBeNull();
            expect(read).toHaveBeenCalledTimes(2);
            const comments = stripCommentsTra.omitted!(before);
            comments.push("changed");
            expect(stripCommentsTra.omitted!(before)).toEqual(["// before"]);
            expect(read).toHaveBeenCalledTimes(2);
        } finally {
            read.mockRestore();
        }
    });
});
