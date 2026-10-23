/**
 * Unique Artifacts v7.16 (`ua/ua.tp2`): each component's body as WeiDU evaluates it, run by the wrapper tp2 beside
 * this file, which keeps the components' labels, languages and predicates for WeiDU and runs this script in each
 * body. Faithful to what the mod does, not to what it meant: the item tables keep WeiDU's array order and its
 * unset-variable expansion (see `buildRegexes`), and every selection matches as WeiDU's macros match.
 *
 * Variables from the wrapper: `modFolder` (`%MOD_FOLDER%`), `tra` (`%lang_dir%/game.tra`), and one
 * `installed:<tp2>:<component or label>` = `0` or `1` per `MOD_IS_INSTALLED` the compatibility section asks;
 * WeiDU answers those from the components installed so far in its run, which a script it starts cannot read.
 */

import type { Area, AreaItem, CreItem, Creature, Game, Store, StoreItem } from "../../crates/core-node/ts/generated.ts";
import type { ModHost } from "../host.ts";
import { engineIs, gameIncludes, gameIs } from "../lib/weidu-game.ts";
import { globalReplace, replaceEvaluate, stringMatchesRegexp } from "../lib/weidu-regex.ts";
import { read2daEntriesNow, readTra } from "../lib/weidu-text.ts";
import type { ModReport } from "../run-mod.ts";

/** UA's reward for an item it removes from a dialog or script: a gold necklace. */
const REWARD = "amul10";
/** The six actions `REPLACE_D_AND_BAF_ITEM` (`lib/functions.tpa`) rewrites, in its order. */
const GIVE_ACTIONS = [
    "GiveItem",
    "GiveItemCreate",
    "CreateItem",
    "CreateItemGlobal",
    "CreateItemNumGlobal",
    "TakeItemReplace",
] as const;
const WEAPON1 = 9;

/** `remove_bonus.tpa`'s two inlined blocks, as UA ships them. */
const JOLUV_BAF = `IF
\tGlobal("wmSpawnJoluv","GLOBAL",0)
\t!Exists("walmart1")
THEN
\tRESPONSE #100
\t\tCreateCreature("wmart1",[1337.1751],4)
\t\tSetGlobal("wmSpawnJoluv","GLOBAL",1)
END
`;
const DEIDRE_BAF = `IF
\tGlobal("wmSpawnDeidre","GLOBAL",0)
THEN
\tRESPONSE #100
\t\tCreateCreature("wmart2",[498.456],12)
\t\tSetGlobal("wmSpawnDeidre","GLOBAL",1)
END
`;

/** A WeiDU two-key array (`$name(~a~ ~b~)`): insertion-ordered, a repeated key keeps its first place. */
class Array2 {
    private readonly entries = new Map<string, { readonly a: string; readonly b: string; value: number }>();

    set(a: string, b: string, value: number): void {
        const key = `${a}\u0000${b}`;
        const entry = this.entries.get(key);
        if (entry === undefined) this.entries.set(key, { a, b, value });
        else entry.value = value;
    }

    get(a: string, b: string): number | undefined {
        return this.entries.get(`${a}\u0000${b}`)?.value;
    }

    /** Every (a, b, value), in insertion order. */
    list(): (readonly [string, string, number])[] {
        return [...this.entries.values()].map((e) => [e.a, e.b, e.value] as const);
    }
}

/** The regex alternatives one file is swept with: a match needs one of them (as a literal) in the file. */
interface Sweep {
    /** The pattern for `DELETE_*_ITEM` and the script pass. */
    readonly anchored: string;
    /** The pattern for the dialog pass. */
    readonly bare: string;
    readonly alternatives: readonly string[];
}

class Ua {
    readonly counts: Record<string, number> = {};
    readonly phases: Record<string, number> = {};
    private mark = performance.now();
    private tra: ReadonlyMap<number, string> | undefined;
    private readonly game: Game;
    private readonly host: ModHost;
    private readonly vars: ReadonlyMap<string, string>;

    constructor(game: Game, host: ModHost, vars: ReadonlyMap<string, string>) {
        this.game = game;
        this.host = host;
        this.vars = vars;
    }

    count(name: string, by = 1): void {
        this.counts[name] = (this.counts[name] ?? 0) + by;
    }

    lap(name: string): void {
        const now = performance.now();
        this.phases[name] = Math.round(now - this.mark);
        this.mark = now;
    }

    variable(name: string): string {
        const value = this.vars.get(name);
        if (value === undefined) throw new Error(`the wrapper passed no --var ${name}`);
        return value;
    }

    /** `MOD_IS_INSTALLED ~<tp2>~ <component>`, as the wrapper evaluated it. */
    installed(tp2: string, component: string): boolean {
        const value = this.variable(`installed:${tp2}:${component}`);
        if (value !== "0" && value !== "1") throw new Error(`installed:${tp2}:${component} is ${value}, not 0 or 1`);
        return value === "1";
    }

    modFile(relative: string): string {
        return this.host.readText(`${this.variable("modFolder")}/${relative}`);
    }

    /** `SAY DESC @<n>`: the string appended to (or found in) the TLK, its strref set as the identified description. */
    sayDesc(resref: string, tra: number): void {
        this.tra ??= readTra(this.host.readText(this.variable("tra")));
        const text = this.tra.get(tra);
        if (text === undefined) throw new Error(`${this.variable("tra")} has no @${tra}`);
        const item = this.game.item(resref);
        try {
            item.identifiedDesc = this.game.tlkAppend(text);
            if (item.commit()) this.count("itm");
        } finally {
            item.close();
        }
    }
}

const lower = (resref: string) => resref.toLowerCase();

/** A document's item resrefs as WeiDU's `READ_ASCII` reads them: up to the first NUL. */
function itemsOfCreature(cre: Creature): string[] {
    return cre.items.map((i) => i.item);
}

/**
 * `DELETE_CRE_ITEM` runs only on a creature `FJ_CRE_VALIDITY` passes: not `charbase`, a whole header, the
 * `CRE V1.0` preamble, and no non-empty section starting inside the header. `size` is the file's length; the
 * header fields read the bytes the check reads.
 */
function creValid(resref: string, size: number, cre: Creature): boolean {
    const header = 0x2d4;
    if (lower(resref) === "charbase" || size < header) return false;
    if (`${cre.signature}${cre.version}`.toUpperCase() !== "CRE V1.0") return false;
    // Each (offset, count) pair the macro checks; the item slots and the items share the items count.
    const sections: [number, number][] = [
        [cre.knownSpellsOffset, cre.knownSpellsCount],
        [cre.spellMemInfoOffset, cre.spellMemInfoCount],
        [cre.memorizedSpellsOffset, cre.memorizedSpellsCount],
        [cre.itemSlotsOffset, cre.itemsCount],
        [cre.itemsOffset, cre.itemsCount],
        [cre.effectsOffset, cre.effectsCount],
    ];
    return !sections.some(([offset, count]) => count !== 0 && offset < header);
}

class Core {
    private readonly itemSource = new Array2();
    private readonly itemSourceCompat = new Array2();
    private readonly itemPresent = new Map<string, number>();
    private readonly isExpanded = new Set<string>();
    private readonly csources = new Map<string, number>();
    private readonly replacement = new Map<string, string>();
    private readonly custom = new Map<string, Sweep>();
    private common: Sweep = { anchored: "", bare: "", alternatives: [] };
    private ffbartBoot: string | undefined;
    private readonly ua: Ua;
    private readonly game: Game;
    private readonly host: ModHost;
    private readonly expanded: boolean;

    constructor(ua: Ua, game: Game, host: ModHost, expanded: boolean) {
        this.ua = ua;
        this.game = game;
        this.host = host;
        this.expanded = expanded;
    }

    private exists(file: string): boolean {
        return this.host.fileExistsInGame(file);
    }

    private refuse(file: string, what: string): never {
        throw new Error(`compatibility/${file} fires on this install (${what}) and is not ported`);
    }

    run(): void {
        this.compatibility();
        this.ua.lap("compatibilityMs");
        this.items();
        this.ua.lap("itemsMs");
        this.areas();
        this.ua.lap("areasMs");
        this.dialogs();
        this.ua.lap("dialogsMs");
        this.scripts();
        this.ua.lap("scriptsMs");
        this.stores();
        this.ua.lap("storesMs");
        this.creatures();
        this.ua.lap("creaturesMs");
    }

    // ---- compatibility/main.tpa, in its order ----

    private compatibility(): void {
        const ua = this.ua;
        const exists = (f: string) => this.exists(f);
        const compat = (item: string, source: string, value: number) => this.itemSourceCompat.set(item, source, value);
        const source = (item: string, src: string, value: number) => this.itemSource.set(item, src, value);
        const arpRestored = () => ua.installed("setup-arestorationp.tp2", "3");

        // arp.tpa
        if (arpRestored()) {
            source("boot08", "viekang.cre", 1);
            source("boot08", "sarvie01.cre", 1);
            source("boot10", "habib.cre", 1);
            source("boot10", "habib2.cre", 1);
            this.ffbartBoot = "boot07";
        }
        // bg1.tpa
        if (gameIs(exists, "bg1 totsc")) this.refuse("bg1.tpa", "APPEND trigger.ids");
        if (gameIncludes(exists, "bg1")) this.refuse("bg1.tpa", "BG1 adjustments");
        // bg1npc.tpa
        if (ua.installed("bg1npc.tp2", "bg1npc_project-banters_quests_interjections")) {
            compat("dagg03", "garrij.dlg", 1);
        }
        // bg2.tpa: Samuel Thunderburp's boots (COMPILE of an inlined D: REPLACE_ACTION_TEXT ~ffbart~)
        if (gameIncludes(exists, "bg2")) {
            this.ffbartBoot ??= "boot10";
            if (!this.game.exists("ffbart", "dlg")) throw new Error("COMPILE ffbart.d: ffbart.dlg is not in the game");
            const changed = this.host.patchDialogActions("ffbart", (action) =>
                globalReplace(
                    action,
                    'GiveItemCreate("boot06",Player1,0,0,0)',
                    `GiveItemCreate("${this.ffbartBoot}",Player1,0,0,0)`,
                    true,
                ),
            );
            ua.count("compatDlgActions", changed);
        }
        // bg2ee.tpa
        if (engineIs(exists, "bg2ee")) this.jarevia();
        // bg2fixpack.tpa
        if (ua.installed("setup-bg2fixpack.tp2", "0")) this.jarevia();
        // bgt.tpa
        if (gameIs(exists, "bgt")) {
            compat("misc72", "ar0602.bcs", 1);
            compat("leat03", "ar0602.bcs", 1);
        }
        // boot02.tpa
        if (gameIncludes(exists, "bg1") && this.expanded) this.refuse("boot02.tpa", "EXTEND_TOP");
        // cursed_items.tpa
        if (exists("#gglow.eff")) {
            if (gameIncludes(exists, "bg1")) this.refuse("cursed_items.tpa", "BG1 area variables");
            if (gameIncludes(exists, "bg2")) {
                compat("ring04", "ar2210.are", 0);
                compat("ring23", "ar2100.are", 0);
                compat("ring23", "ar8800.are", 0);
                compat("ring23", "fw2100.are", 0);
                compat("ring23", "bg2100.are", 0);
                if (!arpRestored()) compat("boot08", "thief7.cre", 1);
            }
        }
        // daulmakan.tpa
        if (exists("d1potcas.itm")) compat("clck05", "ar0602.bcs", 1);
        if (exists("d1ilbrat.itm")) this.refuse("daulmakan.tpa", "REPLACE_TRANS_TRIGGER wsmith01");
        // item_rev.tpa
        if (ua.installed("item_rev/item_rev.tp2", "1030")) this.itemRevisions(compat);
        // helm06.tpa only sets a variable nothing reads.
        // scs.tpa
        if (gameIncludes(exists, "bg2")) {
            if (this.isItemOnCreature("wa2robe", "gorlic01") === 1) {
                compat("wa2robe", "gorlic01.cre", 1);
                compat("wa2robe", "wmart2.sto", 0);
            }
            if (this.isItemOnCreature("clck26", "demilich") === 1) {
                compat("clck26", "demilich.cre", 1);
                compat("clck26", "sahramb3.cre", 0);
            }
        }
        // ring08.tpa
        if (gameIncludes(exists, "bg1") && !gameIs(exists, "bgt eet")) source("ring08", "sunin.cre", 1);
        if (gameIs(exists, "bgt")) source("bgring08", "sunin.cre", 1);
        if (gameIs(exists, "eet")) source("ring08_", "sunin.cre", 1);
        if (gameIncludes(exists, "bg2")) {
            source("ring08", "ar0411.bcs", 1);
            source("ring08", "mgappr02.dlg", 1);
        }
        // rr.tpa
        if (exists("rr#guara.itm")) {
            compat("sw1h10", "aran02.cre", 1);
            compat("sw1h10", "renal.cre", 0);
            compat("sw1h10", "renal.dlg", 0);
        }
        if (exists("rr#stf01.bcs")) {
            compat("sw1h10", "aran02.cre", 1);
            compat("sw1h10", "renal.cre", 0);
            compat("sw1h10", "renal.dlg", 0);
            compat("dagg03", "c6arkan.cre", 0);
            compat("dagg03", "c6arkan3.cre", 0);
        }
        // ruad.tpa
        if (exists("m#ruad.dlg")) this.refuse("ruad.tpa", "Ruad's dialog");
        // tactics.tpa
        if (exists("gblich01.cre")) {
            compat("clck05", "gblich01.cre", 1);
            if (exists("d1potcas.itm")) compat("clck05", "ar0602.bcs", 0);
        }
        // thalantyr.tpa
        if (exists("thsw2h01.itm") && !ua.installed("ua.tp2", "g_ua_allow+2")) {
            this.refuse("thalantyr.tpa", "REPLACE_TRANS_TRIGGER thalan");
        }
        // ts.tpa
        if (exists("kaswor01.itm")) {
            this.deleteStoreItems("wmart1", "wawak");
            compat("wawak", "wmart1.sto", 0);
        }
        // ua.tpa
        if (!ua.installed("ua.tp2", "g_ua_allow+1")) {
            if (gameIncludes(exists, "bg1")) {
                compat("amul14", "nadine.cre", 1);
                compat("amul14", "nadin.dlg", 1);
            }
            if (gameIncludes(exists, "bg2")) compat("amul14", "ar1201.are", 1);
        }
        if (!ua.installed("ua.tp2", "g_ua_allow+2")) {
            if (gameIncludes(exists, "bg1")) this.refuse("ua.tpa", "a BG1 area variable");
            if (gameIncludes(exists, "bg2")) {
                compat("clck02", "ar2300.are", 1);
                compat("ring07", "aran02.cre", 1);
                compat("ring07", "aran.dlg", 1);
            }
        }
        if (!ua.installed("ua.tp2", "g_ua_allow_speed")) {
            this.itemPresent.set("boot01", -1);
            if (gameIncludes(exists, "bg1")) compat("boot01", "drasus.cre", 1);
            if (gameIncludes(exists, "bg2")) compat("boot01", "tokcre01.dlg", 1);
        }
    }

    /** `bg2ee.tpa` and `bg2fixpack.tpa`: Jarevia's halberd for Reviane's. */
    private jarevia(): void {
        const cre = this.game.creature("jarevia");
        try {
            this.deleteCreItem(cre, "jarevia", "halb07");
            cre.replaceItem("halb03", { slots: [WEAPON1], equip: true, twoHanded: true });
            if (cre.commit()) this.ua.count("compatCre");
        } finally {
            cre.close();
        }
    }

    private itemRevisions(compat: (item: string, source: string, value: number) => void): void {
        const pairs: readonly [string, string, number][] = [
            ["amul20", "uddrow24.sto", 0],
            ["amul20", "uddrow25.sto", 1],
            ["belt04", "kalah2.cre", 0],
            ["belt04", "bernard2.sto", 1],
            ["brac15", "ribald.sto", 0],
            ["brac15", "ribald3.sto", 1],
            ["brac26", "bazdra02.cre", 0],
            ["brac26", "senken01.cre", 1],
            ["clck04", "shabod01.cre", 0],
            ["clck04", "rngwlf03.cre", 1],
            ["clck04", "rngwlf04.cre", 1],
            ["clck04", "rngwlf05.cre", 1],
            ["ring05", "grvlch01.cre", 0],
            ["ring05", "udsvir05.sto", 1],
            ["sw1h03", "lehtin.dlg", 0],
            ["sw1h03", "hendak.dlg", 0],
            ["sw1h03", "temhelm.sto", 1],
            ["wa2amu", "wa2mart.sto", 0],
            ["wa2amu", "wmart1.sto", 1],
            ["belt06", "ribald.sto", 0],
            ["belt06", "kpchap01.sto", 1],
            ["belt08", "uddeath2.cre", 0],
            ["belt08", "shadra01.cre", 1],
            ["belt11", "ar5201.are", 0],
            ["belt11", "hgber01.cre", 1],
            ["clck07", "gorch.sto", 0],
            ["clck07", "uhmer01.sto", 1],
            ["clck15", "trmer04.sto", 0],
            ["clck15", "ribald.sto", 1],
            ["clck17", "uddrow23.sto", 0],
            ["clck17", "ribald.sto", 1],
            ["clck25", "uhrang01.cre", 0],
            ["clck25", "rngsha02.cre", 1],
            ["ring03", "govwau01.sto", 0],
            ["ring03", "uhmer03.sto", 1],
            ["ring27", "uddwarf.cre", 0],
            ["ring27", "ribald.sto", 1],
            ["ring28", "ribald.sto", 0],
        ];
        for (const [item, source, value] of pairs) compat(item, source, value);
        if (!this.exists("d1amul01.itm")) compat("ring28", "udsilver.dlg", 1);
        for (const [item, source, value] of [
            ["wa2ring", "wmart2.sto", 0],
            ["wa2ring", "wmart1.sto", 1],
            ["wa2amu", "wmart2.sto", 0],
            ["wa2amu", "wmart1.sto", 1],
            ["sw1h06", "ribald.cre", 0],
            ["sw1h06", "ribald.sto", 1],
        ] as const) {
            compat(item, source, value);
        }
    }

    // ---- core/items.tpa ----

    /** `read_item_sources_2da` over one table: column 1 the item, column 3 its source, row 0 skipped. */
    private readSources(table: string, setExpanded: boolean): void {
        const rows = read2daEntriesNow(this.ua.modFile(`items/${table}`), 4);
        for (const row of rows.slice(1)) {
            const item = lower(row[1] as string);
            let source = row[3] as string;
            if (source.includes("%")) throw new Error(`items/${table}: source ${source} names a variable`);
            // `FILE_EXISTS_IN_GAME ~%source_evaled%~` picks the evaluated name; with nothing to evaluate it is the same.
            source = lower(source);
            if (stringMatchesRegexp(item, "-+")) continue;
            this.itemSource.set(item, source, 1);
            if (setExpanded) this.isExpanded.add(item);
        }
    }

    private items(): void {
        const exists = (f: string) => this.exists(f);
        for (const game of ["bg1", "bg2"] as const) {
            if (!gameIncludes(exists, game)) continue;
            this.readSources(`strict_${game}.md`, false);
            if (this.expanded) this.readSources(`expanded_${game}.md`, true);
        }
        for (const [item, source, value] of this.itemSourceCompat.list()) {
            if (!this.isExpanded.has(item) || this.expanded) this.itemSource.set(item, source, value);
        }
        // cre_replacement.tpa: from row 1, as written (the table has no header row).
        for (const row of read2daEntriesNow(this.ua.modFile("items/replacement.2da"), 2).slice(1)) {
            this.replacement.set(row[0] as string, row[1] as string);
        }
        for (const [item, source, shouldBePresent] of this.itemSource.list()) {
            if (shouldBePresent === 0) continue;
            if (this.itemPresent.get(item) === 0) continue;
            const present = this.isItemInResource(item, source);
            this.itemPresent.set(item, present);
            if (present === 1) this.csources.set(source, 1);
            else this.ua.count("missingFromSource");
        }
        this.buildRegexes();
    }

    /**
     * The sweeps. UA builds its common regex from `%common_regex%`, which is unset there, and WeiDU leaves an
     * unset `%name%` as written: every present item replaces the whole value with `%common_regex%\|<item>`, so
     * the common sweep holds the last present item only (the literal alternative matches no resref). Each canon
     * source's own sweep is built as intended.
     */
    private buildRegexes(): void {
        const custom = new Map<string, string[]>();
        for (const csource of this.csources.keys()) custom.set(csource, []);
        let common: string[] = [];
        for (const [item, present] of this.itemPresent) {
            if (present !== 1) continue;
            common = ["%common_regex%", item];
            for (const [csource, alternatives] of custom) {
                if (this.itemSource.get(item, csource) !== 1) alternatives.push(item);
            }
        }
        const sweep = (alternatives: readonly string[]): Sweep => {
            const bare = alternatives.join("\\|");
            return { bare, anchored: `^\\(${bare}\\)$`, alternatives };
        };
        this.common = sweep(common);
        for (const [csource, alternatives] of custom) this.custom.set(csource, sweep(alternatives));
        this.ua.count("presentItems", [...this.itemPresent.values()].filter((p) => p === 1).length);
        this.ua.count("canonSources", this.csources.size);
    }

    private sweepFor(file: string): Sweep {
        return this.custom.get(file) ?? this.common;
    }

    /** `IS_ITEM_IN_RESOURCE`: 1 present, 0 absent, -1 for an area, creature or store the game lacks. */
    private isItemInResource(item: string, resource: string): number {
        const fileRes = globalReplace(resource, "\\.are$\\|\\.bcs$\\|\\.dlg$\\|\\.cre$\\|\\.sto$", "", true);
        const is = (ext: string) => stringMatchesRegexp(resource, `.*\\.${ext}$`);
        if (is("are")) return this.isItemInArea(item, fileRes);
        if (is("cre")) return this.isItemOnCreature(item, fileRes);
        if (is("sto")) return this.isItemInStore(item, fileRes);
        if (is("bcs")) return this.isItemGiven(item, fileRes, "bcs");
        if (is("dlg")) return this.isItemGiven(item, fileRes, "dlg");
        return 0;
    }

    private same(a: string, b: string): boolean {
        return a.toUpperCase() === b.toUpperCase();
    }

    private isItemInArea(item: string, area: string): number {
        if (!this.game.exists(area, "are")) return -1;
        const doc = this.game.area(area);
        try {
            const items = doc.items;
            return containerItemIndices(doc).some((i) => this.same((items[i] as AreaItem).item, item)) ? 1 : 0;
        } finally {
            doc.close();
        }
    }

    private isItemOnCreature(item: string, creature: string): number {
        if (!this.game.exists(creature, "cre")) return -1;
        const doc = this.game.creature(creature);
        try {
            return itemsOfCreature(doc).some((name) => this.same(name, item)) ? 1 : 0;
        } finally {
            doc.close();
        }
    }

    private isItemInStore(item: string, store: string): number {
        if (!this.game.exists(store, "sto")) return -1;
        const doc = this.game.store(store);
        try {
            return doc.items.some((i) => this.same(i.name, item)) ? 1 : 0;
        } finally {
            doc.close();
        }
    }

    /** `IS_ITEM_GIVEN_OR_CREATED_IN_DIALOG_OR_SCRIPT`: a case-folded search of the decompiled text. */
    private isItemGiven(item: string, resref: string, ext: "bcs" | "dlg"): number {
        // A plain COPY_EXISTING: a missing file stops the component.
        if (!this.game.exists(resref, ext))
            throw new Error(`IS_ITEM_GIVEN_OR_CREATED: ${resref}.${ext} is not in the game`);
        const text = ext === "bcs" ? this.host.scriptText(resref) : this.host.dialogActions(resref).join("\n");
        const folded = text.toLowerCase();
        return GIVE_ACTIONS.some((action) => folded.includes(`${action}("${item}"`.toLowerCase())) ? 1 : 0;
    }

    // ---- core/areas.tpa, d_and_baf.tpa, stores.tpa, creatures.tpa ----

    private areas(): void {
        for (const resref of ["xr2400", "xr2600"])
            this.ua.count("keyEntriesRemoved", this.game.keyDisable(resref, "are"));
        for (const resref of this.game.names("are")) {
            this.deleteAreaItems(resref, this.sweepFor(`${lower(resref)}.are`).anchored);
        }
    }

    private dialogs(): void {
        const skip = new Set(["wsmith01", "botsmith", "thalan", "m#ruad"]);
        for (const resref of this.game.names("dlg")) {
            if (skip.has(lower(resref)) || this.game.read(resref, "dlg").length <= 0x34) continue;
            const sweep = this.sweepFor(`${lower(resref)}.dlg`);
            const changed = this.host.patchDialogActions(
                resref,
                (action) => replaceDAndBafItem(action, sweep.bare),
                quotedAlternatives(sweep),
            );
            if (changed > 0) this.ua.count("dlg");
        }
    }

    private scripts(): void {
        for (const resref of this.game.names("bcs")) {
            const file = `${lower(resref)}.bcs`;
            if (stringMatchesRegexp(file, "^dw#.*") || file === "ar0334.bcs" || file === "botsmith.bcs") continue;
            const custom = this.custom.get(file);
            const pattern = custom?.anchored ?? this.common.bare;
            const changed = this.host.patchScriptText(
                resref,
                (text) => replaceDAndBafItem(text, pattern),
                quotedAlternatives(custom ?? this.common),
            );
            if (changed) this.ua.count("bcs");
        }
    }

    private stores(): void {
        for (const resref of this.game.names("sto")) {
            if (stringMatchesRegexp(resref, "^BAG")) continue;
            this.deleteStoreItems(resref, this.sweepFor(`${lower(resref)}.sto`).anchored);
        }
        // The one ToB starting bag holding a second Ring of Invisibility.
        if (this.game.exists("bag28", "sto")) this.deleteStoreItems("bag28", "ring05");
    }

    private creatures(): void {
        for (const resref of this.game.names("cre")) {
            const file = `${lower(resref)}.cre`;
            const pattern = this.sweepFor(file).anchored;
            const cre = this.game.creature(resref);
            try {
                // REPLACE_CRE_ITEM_MATCH per pair, in the table's order: a later pair sees an earlier one's writes.
                const records = cre.items;
                const names = records.map((r) => r.item);
                for (const [oldItem, newItem] of this.replacement) {
                    if (this.itemSource.get(oldItem, file) === 1) continue;
                    names.forEach((name, i) => {
                        if (!this.same(name, oldItem)) return;
                        (records[i] as CreItem).item = newItem;
                        names[i] = newItem;
                        this.ua.count("creItemsReplaced");
                    });
                }
                this.deleteCreItem(cre, resref, pattern, names);
                if (cre.commit()) this.ua.count("cre");
            } finally {
                cre.close();
            }
        }
    }

    /** `DELETE_AREA_ITEM`: every container item whose resref matches, on a file longer than the header. */
    private deleteAreaItems(resref: string, pattern: string): void {
        if (this.game.read(resref, "are").length <= 0x11b) return;
        const area = this.game.area(resref);
        try {
            if (deleteMatchingAreaItems(area, (name) => stringMatchesRegexp(name, pattern)) > 0 && area.commit()) {
                this.ua.count("are");
            }
        } finally {
            area.close();
        }
    }

    /** `DELETE_STORE_ITEM`: every item for sale whose resref matches, on a file longer than the header. */
    private deleteStoreItems(resref: string, pattern: string): void {
        if (this.game.read(resref, "sto").length <= 0x9a) return;
        const store = this.game.store(resref);
        try {
            if (deleteMatchingStoreItems(store, (name) => stringMatchesRegexp(name, pattern)) > 0 && store.commit()) {
                this.ua.count("sto");
            }
        } finally {
            store.close();
        }
    }

    /**
     * `DELETE_CRE_ITEM` on an open creature whose item resrefs are `names`: nothing unless `FJ_CRE_VALIDITY`
     * passes the file, which is read only once an item matches.
     */
    private deleteCreItem(cre: Creature, resref: string, pattern: string, names = itemsOfCreature(cre)): void {
        const doomed = names.flatMap((name, i) => (stringMatchesRegexp(name, pattern) ? [i] : []));
        if (doomed.length === 0 || !creValid(resref, this.game.read(resref, "cre").length, cre)) return;
        for (const i of doomed.toReversed()) cre.removeItem(i);
        this.ua.count("creItemsRemoved", doomed.length);
    }
}

/**
 * What every match of the sweep holds in a dialog's or script's bytes: one alternative between quotes (the matched
 * resref is a string argument), or `""` for an empty pattern, which matches an empty resref.
 */
function quotedAlternatives(sweep: Sweep): string[] {
    for (const a of sweep.alternatives) {
        for (const special of ["$", "^", "\\", ".", "*", "+", "?", "[", "]"]) {
            if (a.includes(special)) throw new Error(`sweep alternative ${a} is not a literal resref`);
        }
    }
    return sweep.alternatives.length === 0 ? ['""'] : sweep.alternatives.map((a) => `"${a}"`);
}

/** The indices of the items an area's containers hold, each once. */
function containerItemIndices(area: Area): number[] {
    const indices = new Set<number>();
    for (let c = 0; c < area.containers.length; c++) {
        const [first, count] = area.containerItems(c);
        for (let i = first; i < first + count; i++) indices.add(i);
    }
    return [...indices].sort((a, b) => a - b);
}

/** The resrefs of the items an area's containers hold, by item index; `records` is the area's item list. */
function heldNames(area: Area, records: readonly AreaItem[]): Map<number, string> {
    return new Map(containerItemIndices(area).map((i) => [i, (records[i] as AreaItem).item]));
}

function deleteMatchingAreaItems(area: Area, matches: (name: string) => boolean): number {
    const items = area.items;
    const doomed = containerItemIndices(area).filter((i) => matches((items[i] as AreaItem).item));
    for (const i of doomed.toReversed()) area.removeItem(i);
    return doomed.length;
}

function deleteMatchingStoreItems(store: Store, matches: (name: string) => boolean): number {
    const names = store.items.map((i) => i.name);
    let removed = 0;
    for (let i = names.length - 1; i >= 0; i--) {
        if (matches(names[i] as string)) {
            store.removeItem(i);
            removed++;
        }
    }
    return removed;
}

/** `REPLACE_D_AND_BAF_ITEM` with `new_item = amul10`: six `REPLACE_EVALUATE CASE_INSENSITIVE`s in order. */
function replaceDAndBafItem(text: string, oldItem: string): string {
    let out = text;
    for (const action of GIVE_ACTIONS) {
        out = replaceEvaluate(out, `${action}("\\(${oldItem}\\)"\\(.*\\))`, true, (m) => {
            // %MATCH2% is the pattern's second group; the arguments after the resref when `oldItem` has none.
            const rest = m[2];
            if (rest === undefined) throw new Error(`${action}: group 2 did not take part in the match`);
            return `${action}("${REWARD}"${rest})`;
        }).text;
    }
    return out;
}

/** `less_magical/main.tpa`. */
function lessMagical(ua: Ua, game: Game, host: ModHost): void {
    const itemList = new Map<string, string>();
    for (const row of read2daEntriesNow(ua.modFile("less_magical/matches.2da"), 2).slice(1)) {
        itemList.set(row[0] as string, row[1] as string);
    }
    const removes = new Map<string, boolean>();
    for (const [item, replacement] of itemList) {
        removes.set(item, replacement.toUpperCase() === "NONE" || !host.fileExistsInGame(`${replacement}.itm`));
    }
    // Each file's item names are read once and re-read only after a deletion moved the records.
    for (const resref of game.names("sto")) {
        // DELETE_STORE_ITEM's own guard; the file never shrinks to the header within the pass.
        const deletable = game.read(resref, "sto").length > 0x9a;
        const store = game.store(resref);
        try {
            let records: StoreItem[] = store.items;
            let names = records.map((r) => r.name);
            for (const [item, replacement] of itemList) {
                const selects = (name: string) => stringMatchesRegexp(name, item);
                if (removes.get(item) === true) {
                    if (!deletable || !names.some((name) => selects(name))) continue;
                    deleteMatchingStoreItems(store, selects);
                    records = store.items;
                    names = records.map((r) => r.name);
                } else {
                    for (const [i, name] of names.entries()) {
                        if (name.toUpperCase() !== item.toUpperCase()) continue;
                        (records[i] as StoreItem).name = replacement;
                        names[i] = replacement;
                    }
                }
            }
            if (store.commit()) ua.count("sto");
        } finally {
            store.close();
        }
    }
    ua.lap("storesMs");
    for (const resref of game.names("are")) {
        const deletable = game.read(resref, "are").length > 0x11b;
        const area = game.area(resref);
        try {
            let records: AreaItem[] = area.items;
            let names = heldNames(area, records);
            for (const [item, replacement] of itemList) {
                const selects = (name: string) => stringMatchesRegexp(name, `^${item}$`);
                if (removes.get(item) === true) {
                    if (!deletable || ![...names.values()].some((name) => selects(name))) continue;
                    deleteMatchingAreaItems(area, selects);
                    records = area.items;
                    names = heldNames(area, records);
                } else {
                    for (const [i, name] of names) {
                        if (name.toUpperCase() !== item.toUpperCase()) continue;
                        (records[i] as AreaItem).item = replacement;
                        names.set(i, replacement);
                    }
                }
            }
            if (area.commit()) ua.count("are");
        } finally {
            area.close();
        }
    }
    ua.lap("areasMs");
}

export default function main(game: Game, vars: ReadonlyMap<string, string>, host: ModHost): ModReport {
    const ua = new Ua(game, host, vars);
    switch (host.component) {
        case 0:
            ua.sayDesc("amul14", 104);
            break;
        case 1:
            ua.sayDesc("clck02", 105);
            ua.sayDesc("ring07", 106);
            break;
        case 2:
            ua.sayDesc("boot01", 103);
            break;
        case 3:
        case 4:
            new Core(ua, game, host, host.component === 3).run();
            break;
        case 5:
            for (const [resref, block, who] of [
                ["ar0406", JOLUV_BAF, "Joluv"],
                ["ar0702", DEIDRE_BAF, "Deidre"],
            ] as const) {
                if (host.replaceScriptBlock(resref, block, "")) ua.count("bcs");
                else console.error(`ua: ${who} not found`);
            }
            break;
        case 6:
            lessMagical(ua, game, host);
            break;
        default:
            throw new Error(`ua.tp2 has no component ${host.component}`);
    }
    return { counts: ua.counts, phases: ua.phases };
}
