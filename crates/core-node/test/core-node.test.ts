/**
 * The Node-API binding through the generated API, over the bg2ee install under `tmp/games/bg2ee` (gitignored; the
 * suite is skipped without it): read, set, stage and read back; the schema-hash check; a panic surfacing as an
 * exception; dead handles after close; a refused setter value; the creature, area and store operations; the string
 * table and KEY edits.
 */

import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { renderCoreApi, type FormatSource } from "../../../binary/test/tools/core-api";
import { ITM_EXPORT_PATH } from "../../../binary/test/tools/spec-export";
import { loadAddon } from "../ts/addon.ts";
import { Game, SCHEMA_HASH } from "../ts/generated.ts";

const GAME = path.resolve(import.meta.dirname, "../../../tmp/games/bg2ee");
const SPEC_DIR = path.dirname(ITM_EXPORT_PATH);
const PRICE_OFFSET = 0x34;
const WEAPON_1 = 9;
const SHIELD = 2;
const SELECTED_WEAPON = 38;

function source(format: string): FormatSource {
    return {
        exportText: fs.readFileSync(path.join(SPEC_DIR, `${format}.json`), "utf8"),
        topologyText: fs.readFileSync(path.join(SPEC_DIR, `${format}.topology.json`), "utf8"),
    };
}

describe.skipIf(!fs.existsSync(GAME))("core-node binding over bg2ee", () => {
    it("reads an item, sets its price, stages the change and reads the staged bytes back", () => {
        const game = Game.open(GAME);
        const original = Buffer.from(game.read("SW1H01", "itm"));
        const item = game.item("sw1h01");
        expect(item.price).toBe(original.readUInt32LE(PRICE_OFFSET));
        item.price = item.price + 7;
        expect(item.commit()).toBe(true);
        item.close();

        const staged = game.native.stagedBytes("SW1H01", "itm");
        const expected = Buffer.from(original);
        expected.writeUInt32LE(original.readUInt32LE(PRICE_OFFSET) + 7, PRICE_OFFSET);
        expect(staged?.equals(expected)).toBe(true);
        expect(game.native.stagedCount()).toBe(1);
        expect(game.native.validateStaged()).toEqual([]);
        expect(game.native.stagedFindings()).toEqual([]);
    });

    it("stages nothing for a document whose encoding ends as it started", () => {
        const game = Game.open(GAME);
        const item = game.item("SW1H01");
        const price = item.price;
        item.price = price + 1;
        item.price = price;
        expect(item.commit()).toBe(false);
        const creature = game.creature("JAREVIA");
        expect(creature.commit()).toBe(false);
        expect(game.native.stagedCount()).toBe(0);
    });

    it("refuses to bind an API generated from different spec exports, naming both", () => {
        // A spec change rewrites the export's hash; the API rendered from it carries the new one.
        const itm = source("itm");
        const patched = {
            ...itm,
            exportText: itm.exportText.replace(/"hash": "[0-9a-f]+"/, `"hash": "${"0".repeat(64)}"`),
        };
        const rendered = renderCoreApi({ itm: patched, cre: source("cre"), are: source("are"), sto: source("sto") });
        const patchedHash = /SCHEMA_HASH = "([^"]+)"/.exec(rendered)?.[1] ?? "";
        expect(patchedHash.startsWith(`itm:${"0".repeat(64)},cre:`)).toBe(true);
        expect(() => loadAddon().Core.open(GAME, patchedHash)).toThrow(
            `the TypeScript API was generated from spec exports ${patchedHash}, the addon's tables from ${SCHEMA_HASH}`,
        );
        expect(loadAddon().schemaHash()).toBe(SCHEMA_HASH);
    });

    it("turns a panic inside the addon into a JavaScript exception", () => {
        expect(() => loadAddon().panicForTest()).toThrow("deliberate panic for the binding test");
        // The process survived: the addon still answers.
        expect(loadAddon().schemaHash()).toBe(SCHEMA_HASH);
    });

    it("refuses a handle after close, also once its slot holds another document", () => {
        const game = Game.open(GAME);
        const first = game.native.openDoc("SW1H01", "itm");
        game.native.close(first);
        const second = game.native.openDoc("SW1H02", "itm");
        expect(second).not.toBe(first);
        expect(() => game.native.getInt(first, 0, 0, "price")).toThrow(`document handle ${first} is closed`);
        expect(game.native.getInt(second, 0, 0, "price")).toBe(
            Buffer.from(game.read("SW1H02", "itm")).readUInt32LE(PRICE_OFFSET),
        );
    });

    it("refuses a resref containing a space at the setter, changing nothing", () => {
        const game = Game.open(GAME);
        const item = game.item("SW1H01");
        const before = item.inventoryIcon;
        expect(() => {
            item.inventoryIcon = "BAD ICON";
        }).toThrow('inventoryIcon = "BAD ICON" is not up to 8 printable ASCII bytes');
        expect(item.inventoryIcon).toBe(before);
        expect(item.commit()).toBe(false);
    });

    it("runs UA's jarevia.cre sequence: delete the halberd, add the replacement equipped two-handed", () => {
        const game = Game.open(GAME);
        const creature = game.creature("JAREVIA");
        const halberd = creature.items.findIndex((i) => i.item.toUpperCase() === "HALB07");
        expect(halberd).toBeGreaterThanOrEqual(0);
        expect(creature.slot(WEAPON_1)).toBe(halberd);
        creature.removeItem(halberd);
        expect(creature.slot(WEAPON_1)).toBe(-1);
        const index = creature.replaceItem("halb03", { slots: [WEAPON_1], equip: true, twoHanded: true });
        expect([creature.items[index]?.item, creature.slot(WEAPON_1), creature.slot(SELECTED_WEAPON)]).toEqual([
            "HALB03",
            index,
            0,
        ]);
        expect(creature.slot(SHIELD)).toBe(-1);
        expect(creature.commit()).toBe(true);
        expect(game.native.validateStaged()).toEqual([]);
    });

    it("reads an area's container ranges and removes a store's item for sale", () => {
        const game = Game.open(GAME);
        const area = game.area("AR0202");
        const ranges = area.containers.map((_, c) => area.containerItems(c));
        expect(ranges.every(([first, count]) => first + count <= area.items.length)).toBe(true);
        expect(area.commit()).toBe(false);
        const store = game.store("ARLED");
        const before = store.items.length;
        store.removeItem(0);
        expect(store.items.length).toBe(before - 1);
        expect(store.commit()).toBe(true);
        expect(game.native.validateStaged()).toEqual([]);
    });

    it("appends a string to dialog.tlk, reusing an identical one, and stages the table", () => {
        const game = Game.open(GAME);
        const strref = game.tlkAppend("A string no table holds yet.");
        expect(game.tlkAppend("A string no table holds yet.")).toBe(strref);
        expect(game.native.stagedCount()).toBe(1);
    });

    it("serves a staged resource's bytes to later reads and opens, as WeiDU's override does", () => {
        const game = Game.open(GAME);
        const item = game.item("SW1H01");
        item.price = item.price + 3;
        expect(item.commit()).toBe(true);
        item.close();
        const staged = game.native.stagedBytes("SW1H01", "itm");
        expect(Buffer.from(game.read("sw1h01", "itm")).equals(staged ?? Buffer.alloc(0))).toBe(true);
        const again = game.item("SW1H01");
        expect(again.price).toBe(Buffer.from(staged ?? []).readUInt32LE(PRICE_OFFSET));
    });

    it("re-encodes a creature the TypeScript parser refuses, the same bytes on a second pass", () => {
        const addon = loadAddon();
        const canonical = addon.creCanonical(Game.open(GAME).read("OHHGHST1", "cre"));
        expect(addon.creCanonical(canonical).equals(canonical)).toBe(true);
        expect(() => addon.creCanonical(Buffer.from("CRE V1.0"))).toThrow("creature:");
    });

    it("stages chitin.key only when a removal finds an entry", () => {
        const game = Game.open(GAME);
        expect(game.keyDisable("xr2400", "are")).toBe(0);
        expect(game.native.stagedCount()).toBe(0);
    });
});
