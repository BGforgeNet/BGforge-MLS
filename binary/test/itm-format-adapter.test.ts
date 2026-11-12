import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import "../src/register-formats";
import { formatAdapterRegistry } from "../src/format-adapter";
import { itmParser } from "../src/itm";
import { itmDocument, itmBytes } from "../src/itm/index";
import { defaultItmAbility, defaultItmEffect } from "./itm-fixtures";
import type { ParseResult } from "../src/types";
import { defaultCore } from "../src/core/runtime";

const itm = formatAdapterRegistry.get("itm")!;

const REPO_ROOT = path.resolve(__dirname, "..", "..");
const FIXTURE = path.join(REPO_ROOT, "external/infinity-engine/bg2-wildmage/wildmage/wild_spells/itm/wm_sbook.itm");
const hasFixture = fs.existsSync(FIXTURE);

/**
 * Build a synthetic 2-ability ITM where ability0 owns effect[0] and ability1
 * owns effects[1,2]. This is the shape the entity-ops tests use (see
 * makeTwoAbilityBase there): the real single-ability/single-effect fixture has
 * a degenerate partition (its lone effect is equipping-owned) that some effect
 * ops legitimately decline. This base lets the adapter-routing smoke tests
 * exercise every op end-to-end with bytes that actually come back.
 */
function makeTwoAbilityBase(): ParseResult {
    const parsed = itmParser.parse(new Uint8Array(fs.readFileSync(FIXTURE)));
    if (parsed.errors) throw new Error(parsed.errors.join(", "));
    const doc = itmDocument(parsed);
    if (!doc) throw new Error("no canonical doc");

    const effect = (opcode: number) => ({ ...defaultItmEffect(), opcode });
    const base = {
        ...doc,
        header: { ...doc.header, featureBlocksIndex: 0, featureBlocksCount: 0 },
        abilities: [
            { ...defaultItmAbility(), featureBlockIndex: 0, featureBlockCount: 1 },
            { ...defaultItmAbility(), featureBlockIndex: 1, featureBlockCount: 2 },
        ],
        effects: [effect(10), effect(20), effect(21)],
    };

    const reparsed = itmParser.parse(itmBytes(base));
    if (reparsed.errors) throw new Error(`base reparse errors: ${reparsed.errors.join(", ")}`);
    return reparsed;
}

describe("itm adapter structure-op surface", () => {
    it("serializes readable sections despite non-blocking diagnostics", () => {
        const bytes = new Uint8Array(
            fs.readFileSync(path.join(REPO_ROOT, "crates/formats-ie/tests/fixtures/two-abilities.itm")),
        );
        new DataView(bytes.buffer).setUint16(0x70, 0xffff, true);
        const parsed = itmParser.parse(bytes);
        expect(parsed.errors).toEqual([expect.stringContaining("past")]);
        expect(parsed.unreadableSections).toBeUndefined();
        const opened = defaultCore().open(bytes, "itm");
        if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
        try {
            const written = opened.value.write();
            if (!written.ok) throw new Error(written.diagnostics.map((d) => d.message).join("; "));
            expect([...itmParser.serialize!(parsed)]).toEqual([...written.value]);
        } finally {
            opened.value.free();
        }
    });

    it("refuses serialization when a section is unreadable", () => {
        const bytes = new Uint8Array(
            fs.readFileSync(path.join(REPO_ROOT, "crates/formats-ie/tests/fixtures/two-abilities.itm")),
        );
        new DataView(bytes.buffer).setUint16(0x64, 0xffff, true);
        const parsed = itmParser.parse(bytes);
        expect(parsed.unreadableSections).toEqual(["abilities"]);
        expect(() => itmDocument(parsed)).toThrow("abilities section could not be read");
    });

    it("recognizes ability and effect entry paths as removable", () => {
        expect(itm.isRemovableEntry!(["Abilities", "Ability 1"])).toBe(true);
        expect(itm.isRemovableEntry!(["Effects", "Effect 1"])).toBe(true);
        expect(itm.isRemovableEntry!(["ITM Header", "Signature"])).toBe(false);
    });

    it("rejects non-list-section paths for all predicates", () => {
        expect(itm.isRemovableEntry!(["ITM File", "Abilities"])).toBe(false);
    });

    it("buildAddEntryBytes returns bytes for Abilities and Effects (Effects adds a global effect)", () => {
        if (!hasFixture) return;
        const pr = itmParser.parse(new Uint8Array(fs.readFileSync(FIXTURE)));
        expect(pr.errors).toBeUndefined();
        const abilityBytes = itm.buildAddEntryBytes!(pr, ["Abilities"]);
        expect(abilityBytes).toBeInstanceOf(Uint8Array);
        expect((abilityBytes as Uint8Array).byteLength).toBeGreaterThan(0);
        // Effects now supports a section-level add (the new effect is a global/equipping effect).
        const effectBytes = itm.buildAddEntryBytes!(pr, ["Effects"]);
        expect(effectBytes).toBeInstanceOf(Uint8Array);
        expect((effectBytes as Uint8Array).byteLength).toBeGreaterThan(0);
    });

    // End-to-end routing smoke tests: prove the adapter delegates Abilities->ability builders and
    // Effects->effect builders for every op (not just at the predicate layer). Bytes that come back
    // are reparsed to confirm the routed builder produced a valid ITM. Builder-internals are covered
    // in itm-entity-ops.test.ts; these stay tight.
    it("routes ability ops end-to-end and produces reparseable bytes", () => {
        if (!hasFixture) return;
        const pr = makeTwoAbilityBase();

        const removeBytes = itm.buildRemoveEntryBytes!(pr, ["Abilities"], 0);
        expect(removeBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(removeBytes as Uint8Array).errors).toBeUndefined();

        const insertBytes = itm.buildInsertEntryBytes!(pr, ["Abilities"], 0, "after");
        expect(insertBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(insertBytes as Uint8Array).errors).toBeUndefined();

        const duplicateBytes = itm.buildDuplicateEntryBytes!(pr, ["Abilities"], 0);
        expect(duplicateBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(duplicateBytes as Uint8Array).errors).toBeUndefined();

        // Two abilities, so moving index 0 down swaps with index 1 and yields bytes (not a boundary
        // no-op). The contract stays bytes-or-undefined; when bytes come back they must reparse cleanly.
        const moveBytes = itm.buildMoveEntryBytes!(pr, ["Abilities"], 0, "down");
        expect(moveBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(moveBytes as Uint8Array).errors).toBeUndefined();
    });

    it("routes effect ops end-to-end and produces reparseable bytes", () => {
        if (!hasFixture) return;
        const pr = makeTwoAbilityBase();
        // effects[1] (index 1) is the first effect owned by ability1 (slice [1,2]); editing it touches an
        // ability-owned range cleanly. Each op proves the adapter delegates Effects -> effect builders.

        const removeBytes = itm.buildRemoveEntryBytes!(pr, ["Effects"], 2);
        expect(removeBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(removeBytes as Uint8Array).errors).toBeUndefined();

        const insertBytes = itm.buildInsertEntryBytes!(pr, ["Effects"], 1, "after");
        expect(insertBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(insertBytes as Uint8Array).errors).toBeUndefined();

        const duplicateBytes = itm.buildDuplicateEntryBytes!(pr, ["Effects"], 1);
        expect(duplicateBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(duplicateBytes as Uint8Array).errors).toBeUndefined();

        // effects[1] (opcode 20) and effects[2] (opcode 21) are both owned by ability1, so moving
        // index 1 down is a same-owner swap that returns bytes (not a cross-owner boundary no-op).
        const moveBytes = itm.buildMoveEntryBytes!(pr, ["Effects"], 1, "down");
        expect(moveBytes).toBeInstanceOf(Uint8Array);
        expect(itmParser.parse(moveBytes as Uint8Array).errors).toBeUndefined();
    });
});
