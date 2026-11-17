/**
 * Standalone TBAF preserves local enum values without loading dependency modules.
 */
import { describe, expect, it } from "vitest";
import { tbaf as transpile } from "../src/core-node";

describe("bundle(): source with no imports", () => {
    it("transforms a local enum to a flat const even without any imports to bundle", async () => {
        const src =
            'enum SpellId {\n  Shield = "WIZARD_SHIELD",\n}\n\nif (See(Player1)) {\n  Spell(Myself, SpellId.Shield);\n}\n';
        const out = await transpile("/virtual/foo.tbaf", src);
        expect(out).toContain("WIZARD_SHIELD");
        expect(out).not.toContain("SpellId.Shield");
    });
});
