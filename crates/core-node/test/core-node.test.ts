/**
 * The Node-API binding through the generated API, over the bg2ee install under `tmp/games/bg2ee` (gitignored; the
 * suite is skipped without it): read, set, stage and read back; the schema-hash check; a panic surfacing as an
 * exception; dead handles after close; a refused setter value.
 */

import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { renderItemApi } from "../../../binary/test/tools/item-api";
import { ITM_EXPORT_PATH } from "../../../binary/test/tools/spec-export";
import { loadAddon } from "../ts/addon.ts";
import { Game, SCHEMA_HASH } from "../ts/generated.ts";

const GAME = path.resolve(import.meta.dirname, "../../../tmp/games/bg2ee");
const PRICE_OFFSET = 0x34;

describe.skipIf(!fs.existsSync(GAME))("core-node binding over bg2ee", () => {
    it("reads an item, sets its price, stages the change and reads the staged bytes back", () => {
        const game = Game.open(GAME);
        const original = game.native.read("SW1H01", "itm");
        const item = game.item("sw1h01");
        expect(item.price).toBe(original.readUInt32LE(PRICE_OFFSET));
        item.price = item.price + 7;
        expect(item.commit()).toBe(true);
        item.close();

        const staged = game.native.stagedBytes("SW1H01", "itm");
        expect(staged?.readUInt32LE(PRICE_OFFSET)).toBe(original.readUInt32LE(PRICE_OFFSET) + 7);
        const expected = Buffer.from(original);
        expected.writeUInt32LE(original.readUInt32LE(PRICE_OFFSET) + 7, PRICE_OFFSET);
        expect(staged?.equals(expected)).toBe(true);
        expect(game.native.stagedCount()).toBe(1);
        expect(game.native.validateStaged()).toEqual([]);
        expect(game.native.stagedFindings()).toEqual([]);
    });

    it("stages nothing for an item whose bytes end as they started", () => {
        const game = Game.open(GAME);
        const item = game.item("SW1H01");
        const price = item.price;
        item.price = price + 1;
        item.price = price;
        expect(item.commit()).toBe(false);
        expect(game.native.stagedCount()).toBe(0);
    });

    it("refuses to bind an API generated from a different spec export, naming both hashes", () => {
        const exportText = fs.readFileSync(ITM_EXPORT_PATH, "utf8");
        const topology = fs.readFileSync(path.join(path.dirname(ITM_EXPORT_PATH), "itm.topology.json"), "utf8");
        // A spec change rewrites the export's hash; the API rendered from it carries the new one.
        const patched = exportText.replace(/"hash": "[0-9a-f]+"/, `"hash": "${"0".repeat(64)}"`);
        const patchedHash = /SCHEMA_HASH = "([0-9a-f]+)"/.exec(renderItemApi(patched, topology))?.[1];
        expect(patchedHash).toBe("0".repeat(64));
        expect(() => loadAddon().Core.open(GAME, patchedHash ?? "")).toThrow(
            `the TypeScript API was generated from spec export ${"0".repeat(64)}, the addon's tables from ${SCHEMA_HASH}`,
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
        const first = game.native.openItm("SW1H01");
        game.native.close(first);
        const second = game.native.openItm("SW1H02");
        expect(second).not.toBe(first);
        expect(() => game.native.getInt(first, 0, 0, "price")).toThrow(`document handle ${first} is closed`);
        expect(game.native.getInt(second, 0, 0, "price")).toBe(
            game.native.read("SW1H02", "itm").readUInt32LE(PRICE_OFFSET),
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
});
