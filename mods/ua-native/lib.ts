/**
 * What Unique Artifacts' components share: the wrapper's variables, the mod's data files and the give-action rewrite
 * the dialog and script passes use.
 */

import type { Game } from "../../crates/core-node/ts/generated.ts";
import type { ModHost } from "../host.ts";
import { readTra } from "../lib/weidu-text.ts";
import type { ModReport } from "../run-mod.ts";

export type Vars = ReadonlyMap<string, string>;
export type Component = (game: Game, vars: Vars, host: ModHost) => ModReport;

/** A `--var` the wrapper (`ua.tp2`) passes. */
export function variable(vars: Vars, name: string): string {
    const value = vars.get(name);
    if (value === undefined) throw new Error(`ua.tp2 passed no --var ${name}`);
    return value;
}

/** `MOD_IS_INSTALLED`, as the wrapper evaluated it: WeiDU answers from its own run, which the script cannot see. */
export function installed(vars: Vars, tp2: string, component: string): boolean {
    const value = variable(vars, `installed:${tp2}:${component}`);
    if (value !== "0" && value !== "1") throw new Error(`installed:${tp2}:${component} is ${value}, not 0 or 1`);
    return value === "1";
}

/** A file of the mod's own data folder. */
export function modFile(vars: Vars, host: ModHost, relative: string): string {
    return host.readText(`${variable(vars, "modFolder")}/${relative}`);
}

/** Sets an item's identified description to string `@tra` of the mod's language; returns whether the item changed. */
export function describe(game: Game, vars: Vars, host: ModHost, resref: string, tra: number): boolean {
    const text = readTra(host.readText(variable(vars, "tra"))).get(tra);
    if (text === undefined) throw new Error(`${variable(vars, "tra")} has no @${tra}`);
    const item = game.item(resref);
    try {
        item.identifiedDesc = game.tlkAppend(text);
        return item.commit();
    } finally {
        item.close();
    }
}

/** The rows of a whitespace-separated table, `//` comments and blank lines dropped. */
export function tableRows(text: string): string[][] {
    return text
        .split(/\r?\n/)
        .map((line) => line.replace(/\/\/.*/, "").trim())
        .filter((line) => line !== "")
        .map((line) => line.split(/\s+/));
}

/**
 * The `item` and `source` columns of a Markdown item table (`items/*.md`), lower case; the header, the separator and
 * the blank spacer rows between groups skipped.
 */
export function itemTable(text: string): { item: string; source: string }[] {
    return text
        .split(/\r?\n/)
        .filter((line) => line.startsWith("|"))
        .map((line) => line.split("|").map((cell) => cell.trim()))
        .slice(1)
        .map((cells) => ({ item: (cells[1] ?? "").toLowerCase(), source: (cells[2] ?? "").toLowerCase() }))
        .filter(({ item, source }) => item !== "" && source !== "" && !/^-+$/.test(item));
}

/** The actions that give the party an item, as UA rewrites them. */
const GIVE = /\b(GiveItem|GiveItemCreate|CreateItem|CreateItemGlobal|CreateItemNumGlobal|TakeItemReplace)\("([^"]*)"/gi;
const CANONICAL = new Map(
    ["GiveItem", "GiveItemCreate", "CreateItem", "CreateItemGlobal", "CreateItemNumGlobal", "TakeItemReplace"].map(
        (name) => [name.toLowerCase(), name],
    ),
);

/**
 * Rewrites the item of every give or create action in dialog or script text whose item `replacement` maps (it gets
 * the item in lower case); the action's name is written in its canonical case, as WeiDU's rewrite writes it.
 */
export function replaceGivenItems(text: string, replacement: (item: string) => string | undefined): string {
    return text.replace(GIVE, (whole, action: string, item: string) => {
        const next = replacement(item.toLowerCase());
        return next === undefined ? whole : `${CANONICAL.get(action.toLowerCase()) ?? action}("${next}"`;
    });
}

/** The items (lower case) the give or create actions in dialog or script text name. */
export function givenItems(text: string): string[] {
    return [...text.matchAll(GIVE)].map((match) => (match[2] ?? "").toLowerCase());
}

/** The quoted forms of `items`: a file holding none of them has no give action to rewrite. */
export function quoted(items: Iterable<string>): string[] {
    return [...items].map((item) => `"${item}"`);
}
