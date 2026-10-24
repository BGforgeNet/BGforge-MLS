/**
 * Components 3 and 4, "Expanded" and "Strict": each unique item keeps its canonical sources (`items/*.md`, adjusted
 * for other mods) and every other copy goes: removed from area containers, stores and creatures, and replaced by a
 * gold necklace where a dialog or script gives it. An item no canonical source still holds was moved by another mod;
 * it is left alone everywhere.
 */

import type { Area, Creature, CreItem, Game, Store } from "../../crates/core-node/ts/generated.ts";
import type { ModHost } from "../host.ts";
import { engineIs, gameIncludes, gameIs } from "../lib/weidu-game.ts";
import type { ModReport } from "../run-mod.ts";
import { givenItems, installed, itemTable, modFile, quoted, replaceGivenItems, tableRows, type Vars } from "./lib.ts";

/** What a dialog or script gives instead of a removed item. */
const REWARD = "amul10";
const WEAPON1 = 9;
/** A creature's copy both unstealable and undroppable never reaches the party: it is no duplicate. */
const LOCKED = 0x2 | 0x8;
/** Dialogs and scripts of item upgraders and quests that take the item rather than give it. */
const KEEP_DIALOGS = new Set(["wsmith01", "botsmith", "thalan", "m#ruad"]);
const KEEP_SCRIPTS = new Set(["ar0334", "botsmith"]);

/** Where each item is expected: true for a canonical source, false for one another mod moved it from. */
class Canon {
    private readonly sources = new Map<string, Map<string, boolean>>();

    set(item: string, file: string, expected: boolean): void {
        let files = this.sources.get(item);
        if (files === undefined) this.sources.set(item, (files = new Map()));
        files.set(file, expected);
    }

    isCanonical(item: string, file: string): boolean {
        return this.sources.get(item)?.get(file) === true;
    }

    /** Every item with the files it is expected in. */
    entries(): [string, string[]][] {
        return [...this.sources].map(([item, files]) => [item, [...files].filter(([, e]) => e).map(([f]) => f)]);
    }
}

const lower = (s: string) => s.toLowerCase();

/** The item table indices an area's containers hold. */
function containerItems(area: Area): number[] {
    const held = new Set<number>();
    area.containers.forEach((_, c) => {
        const [first, count] = area.containerItems(c);
        for (let i = first; i < first + count; i++) held.add(i);
    });
    return [...held].sort((a, b) => a - b);
}

/** Whether a creature's header is whole: no non-empty section starts inside it (`FJ_CRE_VALIDITY`). */
function wholeCreature(cre: Creature): boolean {
    const header = 0x2d4;
    if (lower(`${cre.signature}${cre.version}`) !== "cre v1.0") return false;
    return ![
        [cre.knownSpellsOffset, cre.knownSpellsCount],
        [cre.spellMemInfoOffset, cre.spellMemInfoCount],
        [cre.memorizedSpellsOffset, cre.memorizedSpellsCount],
        [cre.itemSlotsOffset, cre.itemsCount],
        [cre.itemsOffset, cre.itemsCount],
        [cre.effectsOffset, cre.effectsCount],
    ].some(([offset = 0, count = 0]) => count !== 0 && offset < header);
}

const locked = (item: CreItem) => (item.itemFlags & LOCKED) === LOCKED;

class Core {
    private readonly canon = new Canon();
    private readonly replacement = new Map<string, string>();
    private uniques: string[] = [];
    readonly counts: Record<string, number> = {};
    private readonly game: Game;
    private readonly vars: Vars;
    private readonly host: ModHost;
    private readonly expanded: boolean;
    private readonly exists = (file: string) => this.host.fileExistsInGame(file);

    constructor(game: Game, vars: Vars, host: ModHost, expanded: boolean) {
        this.game = game;
        this.vars = vars;
        this.host = host;
        this.expanded = expanded;
    }

    private count(name: string, by = 1): void {
        this.counts[name] = (this.counts[name] ?? 0) + by;
    }

    private includes(game: "bg1" | "bg2"): boolean {
        return gameIncludes(this.exists, game);
    }

    run(): void {
        const moved = this.compatibility();
        this.readTables();
        for (const [item, file, expected] of moved) this.canon.set(item, file, expected);
        for (const [from, to] of tableRows(modFile(this.vars, this.host, "items/replacement.2da"))) {
            if (from !== undefined && to !== undefined) this.replacement.set(lower(from), to);
        }
        this.uniques = this.canon
            .entries()
            .filter(([item, files]) => this.stillCanonical(item, files))
            .map(([item]) => item);
        this.count("uniques", this.uniques.length);
        this.areas();
        this.dialogs();
        this.scripts();
        this.stores();
        this.creatures();
    }

    /** The unique items a file loses: every unique item except those the file is canonical for. */
    private removedFrom(file: string): Set<string> {
        return new Set(this.uniques.filter((item) => !this.canon.isCanonical(item, file)));
    }

    // ---- which items are unique ----

    private readTables(): void {
        for (const game of ["bg1", "bg2"] as const) {
            if (!this.includes(game)) continue;
            const tables = this.expanded ? [`strict_${game}.md`, `expanded_${game}.md`] : [`strict_${game}.md`];
            for (const table of tables) {
                for (const { item, source } of itemTable(modFile(this.vars, this.host, `items/${table}`))) {
                    if (source.includes("%")) throw new Error(`items/${table}: ${source} names a BG1 area variable`);
                    this.canon.set(item, source, true);
                }
            }
        }
    }

    /** An item stays unique when every canonical source the game has still holds it, and at least one does. */
    private stillCanonical(item: string, files: string[]): boolean {
        const held = files.map((file) => this.holds(file, item)).filter((h) => h !== undefined);
        const unique = held.length > 0 && held.every(Boolean);
        if (!unique) console.error(`ua: ${item} is missing from a canonical source; leaving it everywhere`);
        return unique;
    }

    /** Whether a file holds or gives an item; undefined when the game has no such file. */
    private holds(file: string, item: string): boolean | undefined {
        const [resref = "", ext = ""] = file.split(".");
        if (!this.game.exists(resref, ext)) return undefined;
        const is = (name: string) => lower(name) === item;
        switch (ext) {
            case "are":
                return this.withArea(resref, (a) => containerItems(a).some((i) => is(a.items[i]?.item ?? "")));
            case "cre":
                return this.withCreature(resref, (c) => c.items.some((i) => is(i.item)));
            case "sto":
                return this.withStore(resref, (s) => s.items.some((i) => is(i.name)));
            case "dlg":
                return this.host.dialogActions(resref).some((a) => gives(a, item));
            case "bcs":
                return gives(this.host.scriptText(resref), item);
            default:
                throw new Error(`items: ${file} is not an area, creature, store, dialog or script`);
        }
    }

    // ---- the passes ----

    private areas(): void {
        // These two areas reference a BIF the game does not ship.
        for (const resref of ["xr2400", "xr2600"]) this.count("keyEntriesRemoved", this.game.keyDisable(resref, "are"));
        for (const resref of this.game.names("are")) {
            const gone = this.removedFrom(`${lower(resref)}.are`);
            this.withArea(resref, (area) => {
                const items = area.items;
                for (const i of containerItems(area).toReversed()) {
                    if (gone.has(lower(items[i]?.item ?? ""))) area.removeItem(i);
                }
                if (area.commit()) this.count("are");
            });
        }
    }

    private dialogs(): void {
        for (const resref of this.game.names("dlg")) {
            // A dialog no longer than its header is an empty placeholder.
            if (KEEP_DIALOGS.has(lower(resref)) || this.game.read(resref, "dlg").length <= 0x34) continue;
            const gone = this.removedFrom(`${lower(resref)}.dlg`);
            const changed = this.host.patchDialogActions(
                resref,
                (action) => replaceGivenItems(action, (item) => (gone.has(item) ? REWARD : undefined)),
                quoted(gone),
            );
            if (changed > 0) this.count("dlg");
        }
    }

    private scripts(): void {
        for (const resref of this.game.names("bcs")) {
            const name = lower(resref);
            if (name.startsWith("dw#") || KEEP_SCRIPTS.has(name)) continue;
            const gone = this.removedFrom(`${name}.bcs`);
            const changed = this.host.patchScriptText(
                resref,
                (text) => replaceGivenItems(text, (item) => (gone.has(item) ? REWARD : undefined)),
                quoted(gone),
            );
            if (changed) this.count("bcs");
        }
    }

    private stores(): void {
        for (const resref of this.game.names("sto")) {
            // The ToB starting bags: what a new character begins with.
            if (lower(resref).startsWith("bag")) continue;
            this.removeFromStore(resref, this.removedFrom(`${lower(resref)}.sto`));
        }
        // Except one: a thief's ToB bag holds a second Ring of Invisibility.
        if (this.game.exists("bag28", "sto")) this.removeFromStore("bag28", new Set(["ring05"]));
    }

    private creatures(): void {
        for (const resref of this.game.names("cre")) {
            const file = `${lower(resref)}.cre`;
            const gone = this.removedFrom(file);
            this.withCreature(resref, (cre) => {
                // Duplicates that arm a creature are swapped for a plain item first, so it still fights.
                for (const item of cre.items) {
                    const name = lower(item.item);
                    const plain = this.replacement.get(name);
                    if (plain === undefined || locked(item) || this.canon.isCanonical(name, file)) continue;
                    item.item = plain;
                    this.count("creItemsReplaced");
                }
                // The engine's character-creation template, and creatures whose header is broken, are left as they are.
                if (lower(resref) !== "charbase" && wholeCreature(cre)) {
                    const items = cre.items;
                    for (let i = items.length - 1; i >= 0; i--) {
                        const item = items[i];
                        if (item === undefined || locked(item) || !gone.has(lower(item.item))) continue;
                        cre.removeItem(i);
                        this.count("creItemsRemoved");
                    }
                }
                if (cre.commit()) this.count("cre");
            });
        }
    }

    private removeFromStore(resref: string, gone: ReadonlySet<string>): void {
        this.withStore(resref, (store) => {
            const items = store.items;
            for (let i = items.length - 1; i >= 0; i--) {
                if (gone.has(lower(items[i]?.name ?? ""))) store.removeItem(i);
            }
            if (store.commit()) this.count("sto");
        });
    }

    private withArea<T>(resref: string, f: (area: Area) => T): T {
        const area = this.game.area(resref);
        try {
            return f(area);
        } finally {
            area.close();
        }
    }

    private withCreature<T>(resref: string, f: (cre: Creature) => T): T {
        const cre = this.game.creature(resref);
        try {
            return f(cre);
        } finally {
            cre.close();
        }
    }

    private withStore<T>(resref: string, f: (store: Store) => T): T {
        const store = this.game.store(resref);
        try {
            return f(store);
        } finally {
            store.close();
        }
    }

    // ---- other mods: compatibility/*.tpa ----

    /**
     * Applies what other mods and game variants need before the tables are read, and returns where they moved items:
     * (item, file, expected there), applied over the tables.
     */
    private compatibility(): [string, string, boolean][] {
        const moved: [string, string, boolean][] = [];
        const move = (item: string, file: string, expected: boolean) => moved.push([item, file, expected]);
        const v = this.vars;
        const unported = (what: string) => {
            throw new Error(`compatibility: ${what} applies to this install and is not ported`);
        };
        const arp = installed(v, "setup-arestorationp.tp2", "3");

        // Almateria's Restoration Pack restores items to their old owners.
        let thunderburpBoots = "boot10";
        if (arp) {
            for (const [item, file] of [
                ["boot08", "viekang.cre"],
                ["boot08", "sarvie01.cre"],
                ["boot10", "habib.cre"],
                ["boot10", "habib2.cre"],
            ] as const) {
                move(item, file, true);
            }
            thunderburpBoots = "boot07";
        }
        if (gameIs(this.exists, "bg1 totsc") || this.includes("bg1")) unported("the BG1 adjustments");
        if (installed(v, "bg1npc.tp2", "bg1npc_project-banters_quests_interjections"))
            move("dagg03", "garrij.dlg", true);
        // Samuel Thunderburp gives Mazzy Boots of Lightning Speed (or ARP's Boots of Elvenkind), not Boots of Stealth.
        if (this.includes("bg2")) {
            const from = 'GiveItemCreate("boot06",Player1,0,0,0)';
            const to = `GiveItemCreate("${thunderburpBoots}",Player1,0,0,0)`;
            this.count(
                "compatDlgActions",
                this.host.patchDialogActions("ffbart", (a) => a.split(from).join(to)),
            );
        }
        // Reviane's halberd, which BG2:EE and the BG2 Fixpack move: back from Ribald's stock to Jarevia.
        if (engineIs(this.exists, "bg2ee")) this.jarevia();
        if (installed(v, "setup-bg2fixpack.tp2", "0")) this.jarevia();
        if (gameIs(this.exists, "bgt")) {
            move("misc72", "ar0602.bcs", true);
            move("leat03", "ar0602.bcs", true);
        }
        // Cursed Items Revision.
        if (this.exists("#gglow.eff") && this.includes("bg2")) {
            move("ring04", "ar2210.are", false);
            for (const area of ["ar2100.are", "ar8800.are", "fw2100.are", "bg2100.are"]) move("ring23", area, false);
            if (!arp) move("boot08", "thief7.cre", true);
        }
        // Daulmakan's Item Pack.
        if (this.exists("d1potcas.itm")) move("clck05", "ar0602.bcs", true);
        if (this.exists("d1ilbrat.itm")) unported("Daulmakan's More Work for Cromwell");
        // Item Revisions moves items between owners and stores.
        if (installed(v, "item_rev/item_rev.tp2", "1030")) {
            for (const [item, from, to] of ITEM_REVISIONS) {
                if (from !== "") move(item, from, false);
                if (to !== "") move(item, to, true);
            }
            if (!this.exists("d1amul01.itm")) move("ring28", "udsilver.dlg", true);
            for (const [item, from, to] of ITEM_REVISIONS_STORES) {
                move(item, from, false);
                move(item, to, true);
            }
        }
        // Sword Coast Stratagems moves the Robe of Vecna and the Cloak of Mirroring to liches.
        if (this.includes("bg2")) {
            if (this.holds("gorlic01.cre", "wa2robe") === true) {
                move("wa2robe", "gorlic01.cre", true);
                move("wa2robe", "wmart2.sto", false);
            }
            if (this.holds("demilich.cre", "clck26") === true) {
                move("clck26", "demilich.cre", true);
                move("clck26", "sahramb3.cre", false);
            }
        }
        // The Ring of Wizardry: Morul's stronghold reward.
        if (this.includes("bg1") && !gameIs(this.exists, "bgt eet")) move("ring08", "sunin.cre", true);
        if (gameIs(this.exists, "bgt")) move("bgring08", "sunin.cre", true);
        if (gameIs(this.exists, "eet")) move("ring08_", "sunin.cre", true);
        if (this.includes("bg2")) {
            move("ring08", "ar0411.bcs", true);
            move("ring08", "mgappr02.dlg", true);
        }
        // Rogue Rebalancing gives Aran Linvail the Short Sword of Backstabbing.
        const rrEquipment = this.exists("rr#guara.itm");
        const rrShadowThieves = this.exists("rr#stf01.bcs");
        if (rrEquipment || rrShadowThieves) {
            move("sw1h10", "aran02.cre", true);
            move("sw1h10", "renal.cre", false);
            move("sw1h10", "renal.dlg", false);
        }
        if (rrShadowThieves) {
            move("dagg03", "c6arkan.cre", false);
            move("dagg03", "c6arkan3.cre", false);
        }
        if (this.exists("m#ruad.dlg")) unported("Ruad Ro'fhessa's upgrades");
        // Tactics puts the Cloak of Balduran on the lich in the docks.
        if (this.exists("gblich01.cre")) {
            move("clck05", "gblich01.cre", true);
            if (this.exists("d1potcas.itm")) move("clck05", "ar0602.bcs", false);
        }
        if (this.exists("thsw2h01.itm") && !installed(v, "ua.tp2", "g_ua_allow+2")) unported("Thalantyr's upgrades");
        // Tortured Souls: Kachiko's wakizashi leaves Joluv's stock.
        if (this.exists("kaswor01.itm")) {
            this.removeFromStore("wmart1", new Set(["wawak"]));
            move("wawak", "wmart1.sto", false);
        }
        // UA's own +1, +2 and Speed components keep those items non-unique; otherwise they are unique here.
        if (!installed(v, "ua.tp2", "g_ua_allow+1") && this.includes("bg2")) move("amul14", "ar1201.are", true);
        if (!installed(v, "ua.tp2", "g_ua_allow+2") && this.includes("bg2")) {
            move("clck02", "ar2300.are", true);
            move("ring07", "aran02.cre", true);
            move("ring07", "aran.dlg", true);
        }
        if (!installed(v, "ua.tp2", "g_ua_allow_speed") && this.includes("bg2")) move("boot01", "tokcre01.dlg", true);
        return moved;
    }

    private jarevia(): void {
        this.withCreature("jarevia", (cre) => {
            const items = cre.items;
            for (let i = items.length - 1; i >= 0; i--) {
                if (lower(items[i]?.item ?? "") === "halb07") cre.removeItem(i);
            }
            cre.replaceItem("halb03", { slots: [WEAPON1], equip: true, twoHanded: true });
            if (cre.commit()) this.count("compatCre");
        });
    }
}

/** Whether dialog or script text gives the party `item` (lower case) through one of UA's give actions. */
function gives(text: string, item: string): boolean {
    return givenItems(text).includes(item);
}

/** Item Revisions' moves: (item, file it leaves, file it goes to); an empty name for a one-sided move. */
const ITEM_REVISIONS: readonly (readonly [string, string, string])[] = [
    ["amul20", "uddrow24.sto", "uddrow25.sto"],
    ["belt04", "kalah2.cre", "bernard2.sto"],
    ["brac15", "ribald.sto", "ribald3.sto"],
    ["brac26", "bazdra02.cre", "senken01.cre"],
    ["clck04", "shabod01.cre", "rngwlf03.cre"],
    ["clck04", "", "rngwlf04.cre"],
    ["clck04", "", "rngwlf05.cre"],
    ["ring05", "grvlch01.cre", "udsvir05.sto"],
    ["sw1h03", "lehtin.dlg", ""],
    ["sw1h03", "hendak.dlg", "temhelm.sto"],
    ["wa2amu", "wa2mart.sto", "wmart1.sto"],
    ["belt06", "ribald.sto", "kpchap01.sto"],
    ["belt08", "uddeath2.cre", "shadra01.cre"],
    ["belt11", "ar5201.are", "hgber01.cre"],
    ["clck07", "gorch.sto", "uhmer01.sto"],
    ["clck15", "trmer04.sto", "ribald.sto"],
    ["clck17", "uddrow23.sto", "ribald.sto"],
    ["clck25", "uhrang01.cre", "rngsha02.cre"],
    ["ring03", "govwau01.sto", "uhmer03.sto"],
    ["ring27", "uddwarf.cre", "ribald.sto"],
    ["ring28", "ribald.sto", ""],
];
/** Item Revisions' moves within Ribald's and the Adventurer's Mart's stocks, after the Adalon check. */
const ITEM_REVISIONS_STORES: readonly (readonly [string, string, string])[] = [
    ["wa2ring", "wmart2.sto", "wmart1.sto"],
    ["wa2amu", "wmart2.sto", "wmart1.sto"],
    ["sw1h06", "ribald.cre", "ribald.sto"],
];

export function installCore(game: Game, vars: Vars, host: ModHost, expanded: boolean): ModReport {
    const core = new Core(game, vars, host, expanded);
    core.run();
    return { counts: core.counts };
}
