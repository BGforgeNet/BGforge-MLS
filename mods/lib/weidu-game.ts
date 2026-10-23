/**
 * WeiDU's game predicates over an install: `GAME_IS`, `ENGINE_IS` and `GAME_INCLUDES`, each from WeiDU's own table
 * of marker files tested with `FILE_EXISTS_IN_GAME`. `ENGINE_IS` is `GAME_IS` with the conversion markers (Tutu,
 * BGT, CA, IWD-in-BG2, EET) read as absent, so a conversion answers with the engine it runs on.
 */

export type Exists = (file: string) => boolean;

interface Markers {
    readonly tutu: boolean;
    readonly bgt: boolean;
    readonly ca: boolean;
    readonly iwdinbg2: boolean;
    readonly eet: boolean;
    readonly bg2: boolean;
    readonly tob: boolean;
    readonly iwd2: boolean;
    readonly pst: boolean;
    readonly bg1: boolean;
    readonly tosc: boolean;
    readonly iwd1: boolean;
    readonly how: boolean;
    readonly tolm: boolean;
    readonly ttsc: boolean;
    readonly bgee: boolean;
    readonly bg2ee: boolean;
    readonly iwdee: boolean;
    readonly pstee: boolean;
}

function markers(exists: Exists, gameCheck: boolean): Markers {
    const conversion = (file: string) => gameCheck && exists(file);
    return {
        tutu: conversion("fw0125.are"),
        bgt: conversion("ar7200.are"),
        ca: conversion("tc1300.are"),
        iwdinbg2: conversion("ar9201.are"),
        eet: conversion("eet.flag"),
        bg2: exists("ar0083.are"),
        tob: exists("ar6111.are"),
        iwd2: exists("ar6050.are"),
        pst: exists("ar0104a.are"),
        bg1: exists("ar0125.are"),
        tosc: exists("ar2003.are"),
        iwd1: exists("ar2116.are"),
        how: exists("ar9109.are"),
        tolm: exists("ar9715.are"),
        ttsc: exists("fw2003.are"),
        bgee: exists("oh1000.are"),
        bg2ee: exists("oh6000.are"),
        iwdee: exists("howparty.2da"),
        pstee: exists("pstchar.2da"),
    };
}

function is(name: string, m: Markers): boolean {
    switch (name.toUpperCase()) {
        case "BG2":
        case "SOA":
            return m.bg2 && !m.tutu && !m.tob && !m.ca && !m.iwdinbg2;
        case "TOB":
            return m.bg2 && !m.tutu && m.tob && !m.ca && !m.iwdinbg2 && !m.bg2ee;
        case "IWD2":
            return m.iwd2;
        case "PST":
            return m.pst && !m.pstee;
        case "BG1":
            return m.bg1 && !m.tosc && !m.bg2;
        case "TOTSC":
            return m.bg1 && m.tosc && !m.bg2 && !m.iwd1 && !m.bgee;
        case "IWD":
        case "IWD1":
            return m.iwd1 && !m.how && !m.tolm && !m.bg2;
        case "HOW":
            return m.iwd1 && m.how && !m.tolm && !m.bg2;
        case "TOTLM":
            return m.iwd1 && m.how && m.tolm && !m.bg2 && !m.iwdee;
        case "TUTU":
            return m.tutu && !m.ttsc;
        case "TUTU_TOTSC":
        case "TUTU+TOTSC":
            return m.tutu && m.ttsc;
        case "BGT":
            return m.bgt;
        case "CA":
            return m.ca;
        case "IWD-IN-BG2":
        case "IWD_IN_BG2":
        case "IWDINBG2":
            return m.bg2 && m.iwdinbg2;
        case "BG2EE":
            return m.bg2ee && !m.eet;
        case "BGEE":
            return m.bgee && !m.bg2ee && !m.eet;
        case "IWDEE":
            return m.iwdee;
        case "PSTEE":
            return m.pstee;
        case "EET":
            return m.eet;
        default:
            throw new Error(`GAME_IS has no rule for ${name}`);
    }
}

const split = (names: string) => names.split(/[ \t]+/).filter((n) => n !== "");

/** `GAME_IS ~<names>~`: whether the install is any of the space-separated games. */
export function gameIs(exists: Exists, names: string): boolean {
    const m = markers(exists, true);
    return split(names).some((name) => is(name, m));
}

/** `ENGINE_IS ~<names>~`. */
export function engineIs(exists: Exists, names: string): boolean {
    const m = markers(exists, false);
    return split(names).some((name) => is(name, m));
}

const INCLUDES: Readonly<Record<string, string>> = {
    BG1: "BG1 TOTSC TUTU TUTU_TOTSC BGT BGEE EET",
    TOTSC: "TOTSC TUTU_TOTSC BGT BGEE EET",
    BG2: "SOA TOB BGT BG2EE EET",
    SOA: "SOA TOB BGT BG2EE EET",
    TOB: "TOB BGT BG2EE EET",
    PST: "PST PSTEE",
    IWD1: "IWD HOW TOTLM IWD_IN_BG2 IWDEE",
    IWD: "IWD HOW TOTLM IWD_IN_BG2 IWDEE",
    HOW: "HOW TOTLM IWD_IN_BG2 IWDEE",
    TOTLM: "TOTLM IWD_IN_BG2 IWDEE",
    IWD2: "IWD2",
    CA: "CA",
};

/**
 * `GAME_INCLUDES ~<content>~`: whether the install carries that content, as the set of games WeiDU lists for it.
 * `SOD` (a lookup in `CAMPAIGN.2DA`) is refused rather than answered from the marker table.
 */
export function gameIncludes(exists: Exists, content: string): boolean {
    const games = INCLUDES[content.toUpperCase()];
    if (games === undefined) throw new Error(`GAME_INCLUDES has no rule for ${content}`);
    return gameIs(exists, games);
}
