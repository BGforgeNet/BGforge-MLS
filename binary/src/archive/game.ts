/**
 * A game's live resource namespace: parse `chitin.key` once, build one in-memory resolution tree over the
 * override folders and the BIFs, and read/write/remove against that tree - mutations update it in place, never
 * re-scanning the filesystem. BIFs are opened lazily and read a resource at a time (positioned), so large BIFs
 * are never bulk-loaded. Call `close()` to release open BIF fds.
 *
 * Resolution matches WeiDU (the toolchain this emulates): override loose files win over BIFs, and among BIF
 * duplicates the last KEY entry wins (see `./key`). WeiDU's default override search is `<game>/override` alone,
 * so that is the default here. `engineOverrideFolders()` supplies the fuller engine stack for callers who want
 * it.
 */

import * as fs from "fs";
import * as path from "path";
import { openBif, type BifArchive } from "./bif";
import { atomicWriteFileSync, fileSource } from "./byte-source";
import { detectGameIdentity, refineGameFlavour, type GameIdentity } from "./game-type";
import { parseKey, type KeyIndex } from "./key";
import { RESOURCE_TYPE_TIS, resourceTypeCode, resourceTypeExt } from "./resource-type";
import { readIdsViews } from "./ids";
import { nonAsciiByteCount } from "./text-resource";
import { parse2daRowNames, parse2daTable, type TwoDaTable } from "./two-da";
import { openTlk, type Tlk } from "./tlk";

/** IDS and 2DA resource types (IESDP general.htm resource-type table). */
const IDS_RESTYPE = 0x03f0;
const TWO_DA_RESTYPE = 0x03f4;

export interface GameResourceRef {
    readonly resref: string;
    readonly type: number;
    readonly ext: string | undefined;
    /** Where the winning copy lives: a BIF name, or `<folder>/<file>` for an override loose file. */
    readonly bif: string;
}

/**
 * A resource's physical home, resolved enough for a caller to read it without this `Game`.
 *
 * A BIF holds files and tilesets in separate tables, so `tileset` says which one `entry` indexes -
 * the same split `read` dispatches on internally.
 */
export type ResourceLocation =
    | { kind: "file"; path: string }
    | { kind: "bif"; archivePath: string; entry: number; tileset: boolean };

export interface Game {
    readonly key: KeyIndex;
    /** Detected game type/edition (WeiDU-style), for display and for the TLK-encoding default. */
    readonly identity: GameIdentity;
    /** Every resolvable resource, winner per (resref, type). */
    list(): GameResourceRef[];
    /**
     * Extract one resource's winning bytes. `type` may be a resType number or an extension ("itm"/".itm");
     * omit it only for a resource the KEY knows (its type is looked up there). An override loose file wins
     * over the biffed copy.
     */
    read(resref: string, type?: number | string): Uint8Array;
    /**
     * Whether the resource can actually be read: it has a loose override, or its winning BIF is installed. False
     * when the only source is a BIF that no data root holds (some KEYs reference absent developer archives like
     * `PROGTEST.BIF`). Cheap and memoized - use it to skip or flag unopenable resources instead of failing.
     */
    canRead(resref: string, type: number | string): boolean;
    /**
     * Where a resource's winning copy physically lives, for a caller that will read it itself rather than
     * through `read` - a worker thread, say, which cannot share this handle. Undefined in exactly the cases
     * `canRead` reports false: no such resource, or a winning BIF that is not installed.
     */
    locate(resref: string, type?: number | string): ResourceLocation | undefined;
    /**
     * Install a resource as a loose file (atomically) and update the tree in place, so a later `read` returns
     * it without any re-scan. Writes to the `override` folder by default; `options.folder` must be one of the
     * configured override folders. `type` is a resType number or extension (needed to name the file).
     */
    write(resref: string, type: number | string, bytes: Uint8Array, options?: { folder?: string }): void;
    /**
     * Delete a resource's loose file from an override folder and update the tree in place: the winner falls
     * back to whatever it shadowed (a lower override folder or the BIF copy). Returns false if no such loose
     * file was tracked. BIF content cannot be removed.
     */
    remove(resref: string, type: number | string, options?: { folder?: string }): boolean;
    /**
     * Re-scan the override folders and rebuild their layer of the resolution tree, picking up loose files
     * another tool (WeiDU, Near Infinity, a file manager) wrote since the game was opened, and dropping ones it
     * deleted. The KEY/BIF layer, open archive handles and the TLK/IDS caches are untouched - a KEY change
     * needs a reopen, not a re-scan.
     */
    rescan(): void;
    /**
     * The loose file a `write` to this folder would REPLACE, or undefined when it would create a new one.
     *
     * Asks the same question `write` answers for itself when it reuses an existing file's path, so a caller
     * that must confirm a destructive overwrite decides from the same fact rather than from its own guess at
     * the naming and casing rules.
     */
    looseFile(resref: string, type: number | string, options?: { folder?: string }): string | undefined;
    /**
     * Write an auxiliary loose file (e.g. a JSON snapshot sidecar) into the `override` folder under the given
     * name. Unlike `write`, this is NOT a game resource: it is not indexed, and the open-time scan ignores it
     * because its extension has no resType, so it never appears in `list()`. Returns the written path.
     */
    writeAuxFile(fileName: string, bytes: Uint8Array): string;
    /** The path an auxiliary loose file already occupies (see `writeAuxFile`), or undefined if absent. */
    auxFile(fileName: string): string | undefined;
    /** Read an auxiliary loose file from the `override` folder (see `writeAuxFile`), or undefined if absent. */
    readAuxFile(fileName: string): Uint8Array | undefined;
    /**
     * The game's TLK string table, opened lazily and cached; `undefined` if the game lacks it. `variant`
     * selects the male/default `dialog.tlk` (default) or the female `dialogF.tlk`. Records reference strings by
     * strref - resolve them via `tlk()?.get(strref)`.
     */
    tlk(variant?: "male" | "female"): Tlk | undefined;
    /**
     * An IDS lookup table from THIS install, by resref (e.g. `ids("SNDSLOT")`). Undefined when the game has no
     * such table. Read from the game rather than vendored because the mapping is per-install: BG1's
     * SOUNDOFF.IDS and BG2's SNDSLOT.IDS disagree on most sound slots, and mods extend these tables.
     */
    ids(resref: string): ReadonlyMap<number, string> | undefined;

    /**
     * Every row of an IDS table, keyed by value. Tables name one value more than once - BG2:ToB's ACTION.IDS
     * does it 32 times, and id 160's two rows take different argument types - so a caller that must choose
     * between them reads this and decides from the record it holds. `ids` keeps one row and cannot serve that.
     */
    idsAll(resref: string): ReadonlyMap<number, readonly string[]> | undefined;
    /**
     * A 2DA table from THIS install as row index -> row NAME (e.g. `twoDa("MSCHOOL")`). Undefined when the game
     * has no such table - `itemtype.2da` ships only with the Enhanced Editions, for instance. Read from the game
     * for the same reason as `ids`: the tables are per-install and mod-extensible.
     */
    twoDa(resref: string): ReadonlyMap<number, string> | undefined;
    /**
     * The same 2DA read WITH its columns and cells (e.g. `twoDaTable("KITLIST")`), for a consumer that needs a
     * table's data rather than only its row names - KITLIST's `UNUSABLE` column carries the ITM kit-usability
     * mask. Undefined when the game has no such table.
     */
    twoDaTable(resref: string): TwoDaTable | undefined;
    close(): void;
}

export interface OpenGameOptions {
    /**
     * Which override-folder stack to search:
     * - `"weidu"` (default) - WeiDU-like: the literal `<game>/override` folder only. Use this when resolution
     *   must match what WeiDU (and the installer emulating it) would see.
     * - `"engine"` - the fuller engine stack (IESDP `appendices/override.htm`): movies, characters,
     *   portraits/portrait, sounds, scripts, override, plus `lang/<lang>/{movies,sounds}` when `lang` is set.
     *   Use this for a viewer that should resolve exactly what the running game would.
     *
     * `overrideFolders` overrides this entirely.
     */
    mode?: "weidu" | "engine";
    /**
     * EE language folder (e.g. "en_US"). Optional: an explicit value is always honored; otherwise, for EE games
     * only, it is auto-resolved WeiDU-style from `weidu.conf` or the sorted-first `lang/<x>` that has a
     * `dialog.tlk`, so `dialog.tlk` and the `lang/<lang>/{movies,sounds}` override folders resolve without the
     * caller knowing the language. Classic games have no auto-resolution (their `dialog.tlk` sits at the root).
     */
    lang?: string;
    /**
     * Explicit override-folder stack (relative to the game dir), searched highest priority first. Takes
     * precedence over `mode` - the escape hatch for a custom stack (e.g. adding the EE `home:` user-profile
     * folders, which need OS-specific profile resolution).
     */
    overrideFolders?: readonly string[];
    /**
     * Text encoding for the game's TLK strings. EE installs are auto-detected the way WeiDU does (marker
     * resources in the KEY) and read as UTF-8; classic installs default to windows-1252. Set this to the game
     * language's actual Windows codepage for non-Western classic games - "windows ANSI" is not always cp1252
     * (e.g. `"windows-1251"` Russian, `"windows-1250"` Polish/Czech). Any label the platform's `TextDecoder`
     * accepts; overrides the auto-detect.
     */
    encoding?: string;
    /**
     * Receives a warning the library can carry on past: today, an IDS or 2DA table holding bytes outside ASCII.
     * Tables are read as windows-1252 whatever `encoding` says, since the engine's tables hold identifiers,
     * numbers and resrefs in every localization; a table that does not is reported here, once per table, rather
     * than decoded by a guess. Unset, the warning is dropped.
     */
    onWarning?: (message: string) => void;
}

/** WeiDU's default override search: `<game>/override` only. */
const WEIDU_OVERRIDE_FOLDERS: readonly string[] = ["override"];

/**
 * The engine's fuller install-side override stack, highest priority first (IESDP `appendices/override.htm`) -
 * broader than WeiDU's default. Classic games only have characters/portrait/sounds/scripts/override; the
 * EE-only folders simply won't exist and are skipped. Both "portraits" (EE) and "portrait" (classic) are
 * searched. The EE `home:` user-profile folders need OS profile resolution and are not included.
 */
export function engineOverrideFolders(lang?: string): string[] {
    return [
        ...(lang ? [`lang/${lang}/movies`] : []),
        "movies",
        "characters",
        "portraits",
        "portrait",
        ...(lang ? [`lang/${lang}/sounds`] : []),
        "sounds",
        "scripts",
        "override",
    ];
}

// A resolved source for one (resref, type): a loose override file or a BIF locator. `rank` orders precedence -
// lower wins (override folders take their index in the stack; the BIF sits below all of them).
type Source =
    | { kind: "file"; folder: string; path: string; rank: number }
    | {
          kind: "bif";
          bifIndex: number;
          fileIndex: number;
          tilesetIndex: number;
          type: number;
          rank: number;
      };

/** A lookup table's cached answer: null when the game does not ship it, its error when it cannot be read. */
type TableEntry<T> = null | { table: T } | { error: Error };

interface TreeEntry {
    resref: string; // uppercased
    type: number;
    sources: Source[]; // sorted by rank ascending; sources[0] is the winner
}

/**
 * Run a read or listing of `target`, answering undefined when it is not there: ENOENT, or ENOTDIR for a plain
 * file where a folder was expected. Any other failure (EACCES and the like) is refused, naming the target, since
 * reading an unreadable input as absent would quietly change what the game resolves to.
 */
function ifPresent<T>(action: "read" | "list", target: string, run: () => T): T | undefined {
    try {
        return run();
    } catch (error) {
        const code = error instanceof Error && "code" in error ? error.code : undefined;
        if (code === "ENOENT" || code === "ENOTDIR") return undefined;
        throw new Error(`Cannot ${action} ${target}: ${typeof code === "string" ? code : String(error)}`, {
            cause: error,
        });
    }
}

/**
 * Resolve `name` in `dir` allowing a case difference (IE ships lowercase names; case-sensitive hosts differ).
 *
 * Not memoized, deliberately: the exact-path probe answers first, so a correctly-cased hit costs one `stat`
 * and never lists the directory. Only a miss or a case mismatch pays the scan, and a cache would then have to
 * be invalidated on every write and remove for a saving the common path does not need.
 */
function resolveCaseInsensitive(dir: string, name: string): string | undefined {
    const exact = path.join(dir, name);
    if (fs.existsSync(exact)) return exact;
    const entries = ifPresent("list", dir, () => fs.readdirSync(dir));
    if (entries === undefined) return undefined;
    const lower = name.toLowerCase();
    const hit = entries.find((e) => e.toLowerCase() === lower);
    return hit ? path.join(dir, hit) : undefined;
}

/** Any single line terminator, as a regex `.` and `$` see them. */
const LINE_BREAK = /[\n\r\u2028\u2029]/;

/**
 * The value of a `lang_dir = <value>` line, else undefined. Plain string code rather than one regex: leading
 * `\s*` plus a lazy value and trailing `\s*` backtrack quadratically on long whitespace runs.
 */
function confLangDir(line: string): string | undefined {
    const head = line.trimStart();
    if (head.slice(0, 8).toLowerCase() !== "lang_dir") return undefined;
    const rest = head.slice(8).trimStart();
    if (!rest.startsWith("=")) return undefined;
    return rest.slice(1).trim() || undefined;
}

/** Read `weidu.conf`'s `lang_dir` (the user's selected EE language folder), if present. */
function readWeiduConfLang(gameDir: string): string | undefined {
    const conf = resolveCaseInsensitive(gameDir, "weidu.conf");
    if (!conf) return undefined;
    const text = ifPresent("read", conf, () => fs.readFileSync(conf, "utf8"));
    for (const line of text?.split(LINE_BREAK) ?? []) {
        const value = confLangDir(line);
        if (value) return value;
    }
    return undefined;
}

/**
 * Resolve the EE language folder the way WeiDU does: an explicit `lang` wins; otherwise for EE games take
 * `weidu.conf`'s `lang_dir`, falling back to the sorted-first `lang/<x>` subdir that actually contains a
 * `dialog.tlk`. Classic games keep `dialog.tlk` at the root and have
 * no language folder (returns undefined). The returned name is matched case-insensitively downstream, so a
 * `weidu.conf` `en_us` still resolves the real `lang/en_US`.
 */
function resolveLangDir(gameDir: string, edition: string, explicitLang?: string): string | undefined {
    if (explicitLang) return explicitLang;
    if (edition !== "ee") return undefined;
    const langRoot = resolveCaseInsensitive(gameDir, "lang");
    if (!langRoot) return undefined;
    const hasDialog = (sub: string): boolean => {
        const subDir = resolveCaseInsensitive(langRoot, sub);
        return subDir !== undefined && resolveCaseInsensitive(subDir, "dialog.tlk") !== undefined;
    };
    const confLang = readWeiduConfLang(gameDir);
    if (confLang && hasDialog(confLang)) return confLang;
    const entries = ifPresent("list", langRoot, () => fs.readdirSync(langRoot));
    return entries?.filter((e) => hasDialog(e)).sort()[0];
}

/**
 * True for a game-relative path that would leave the install: a `..` segment, or an absolute/drive-rooted
 * name. KEY-supplied BIF names reach `resolveGamePath` straight from file bytes, and no real KEY uses either
 * form, so they are refused rather than resolved. Symlinked data directories keep working - they carry no
 * `..` and are followed transparently by the `stat`/read below.
 */
function escapesGameDir(relative: string): boolean {
    if (path.isAbsolute(relative) || /^[a-z]:/i.test(relative)) return true;
    // Both separators: a name from a setting or a caller is not normalized as a KEY's is, and on Windows a
    // backslash is one.
    return relative.split(/[\\/]/).some((seg) => seg === "..");
}

/**
 * A name joined under a game folder must be one plain filename segment, whichever way it goes: a path would
 * reach into a folder below, or out of the install through `..` or a rooted name.
 */
function assertPlainName(name: string, verb: "read" | "write"): void {
    if (name === "" || name === "." || name === ".." || /[\\/]/.test(name) || escapesGameDir(name)) {
        throw new Error(`Refusing to ${verb} "${name}": not a plain file name`);
    }
}

/** Resolve a game-relative path (`data/foo.bif`, `lang/en_US/override`) segment by segment, case-insensitively. */
function resolveGamePath(gameDir: string, relative: string): string | undefined {
    if (escapesGameDir(relative)) return undefined;
    let cur = gameDir;
    for (const seg of relative.split("/").filter((s) => s !== "")) {
        const next = resolveCaseInsensitive(cur, seg);
        if (!next) return undefined;
        cur = next;
    }
    return cur === gameDir ? undefined : cur;
}

/**
 * BIF search roots relative to the game dir, matching how WeiDU / the engine find a biffed archive across the
 * install's data locations (a KEY biff name like `data/cdcreani.bif` is not always under `<game>/`). We combine
 * `baldur.ini`'s `[Alias]` CD/HD0 mappings - reduced to paths RELATIVE to HD0, since their absolute Windows
 * values don't transfer - with the standard defaults (`data`, `cache`, `CD1`..`CD6`). Order matters: the game
 * root first (HD0), so a BIF present both loose and under a CD dir resolves to the loose copy.
 */
function bifSearchRelRoots(gameDir: string): string[] {
    const roots = new Set<string>([""]); // "" = the game dir itself (HD0)
    const iniPath = resolveCaseInsensitive(gameDir, "baldur.ini");
    const text =
        iniPath === undefined ? undefined : ifPresent("read", iniPath, () => fs.readFileSync(iniPath, "latin1"));
    if (text !== undefined) {
        const alias: Record<string, string> = {};
        let inAlias = false;
        for (const line of text.split(/\r?\n/)) {
            const section = /^\s*\[(.+?)\]\s*$/.exec(line);
            if (section) {
                inAlias = section[1]!.toLowerCase() === "alias";
            } else if (inAlias) {
                // Key and `=` by regex, the value by trim: a lazy `(.+?)\s*$` tail backtracks quadratically.
                const body = line.trimStart();
                const kv = /^([A-Za-z0-9]+)\s*:?=/.exec(body);
                const value = kv ? body.slice(kv[0].length).trim() : "";
                if (kv && value !== "" && !LINE_BREAK.test(value)) alias[kv[1]!.toUpperCase()] = value;
            }
        }
        const norm = (p: string): string => {
            const slashed = p.replaceAll("\\", "/");
            // A loop, not /\/+$/: that regex rescans a long slash run from every start when the tail rejects.
            let end = slashed.length;
            while (end > 0 && slashed[end - 1] === "/") end--;
            return slashed.slice(0, end).toLowerCase();
        };
        const hd0 = alias["HD0"] ? norm(alias["HD0"]) : undefined;
        for (const [name, value] of Object.entries(alias)) {
            if (name === "HD0") continue;
            const cd = norm(value);
            if (hd0 && cd.startsWith(`${hd0}/`)) roots.add(cd.slice(hd0.length + 1));
            else if (hd0 && cd === hd0) roots.add("");
        }
    }
    for (const rel of ["data", "cache", "CD1", "CD2", "CD3", "CD4", "CD5", "CD6"]) roots.add(rel);
    return [...roots];
}

/** Opens an archive file, naming it in any refusal: an install has hundreds, and a parser is handed bytes alone. */
function named<T>(file: string, open: () => T): T {
    try {
        return open();
    } catch (error) {
        const reason = error instanceof Error ? error.message : String(error);
        throw new Error(reason.startsWith(file) ? reason : `${file}: ${reason}`, { cause: error });
    }
}

export function openGame(gameDir: string, options: OpenGameOptions = {}): Game {
    const keyPath = resolveCaseInsensitive(gameDir, "chitin.key");
    if (!keyPath) throw new Error(`chitin.key not found in ${gameDir}`);
    const key = named(keyPath, () => parseKey(fs.readFileSync(keyPath)));
    const openBifs = new Map<number, BifArchive>();
    const failedBifs = new Map<number, unknown>();
    const bifRelRoots = bifSearchRelRoots(gameDir);

    // Game identity via WeiDU's KEY-marker autodetect (see ./game-type). TLK encoding follows the edition:
    // EE -> UTF-8; classic -> the language's Windows codepage (windows-1252 default, overridable, since
    // "windows ANSI" is not always cp1252). null in the tlk cache = the file is absent.
    // Coarse identity (KEY markers) drives encoding/lang; the flavour is refined against the live game below.
    const baseIdentity = detectGameIdentity(key);
    const tlkEncoding = options.encoding ?? (baseIdentity.edition === "ee" ? "utf-8" : "windows-1252");
    const tlkCache = new Map<"male" | "female", Tlk | null>();
    const idsCache = new Map<string, TableEntry<ReturnType<typeof readIdsViews>>>();
    const twoDaCache = new Map<string, TableEntry<ReadonlyMap<number, string>>>();
    const twoDaTableCache = new Map<string, TableEntry<TwoDaTable>>();

    /**
     * One resource-backed lookup table, parsed on first use and cached by resref.
     *
     * An absent table is a normal answer - not every game ships every IDS, and `itemtype.2da` is
     * Enhanced-Edition-only - so a miss caches as null rather than re-reading on every lookup. A table that is
     * there but cannot be read is a fault, cached as its error and thrown on every lookup, naming the table.
     * Shared by the four table accessors below, which otherwise differ only in their cache, parser and type.
     */
    function cachedTable<T>(
        cache: Map<string, TableEntry<T>>,
        resref: string,
        resType: number,
        parse: (bytes: Uint8Array) => T,
        encodingCount?: (table: T) => number,
    ): T | undefined {
        const cacheKey = resref.toLowerCase();
        let entry = cache.get(cacheKey);
        if (entry === undefined) {
            if (winningSource(resref, resType) === undefined) {
                entry = null;
            } else {
                try {
                    const bytes = readResource(resref, resType);
                    const table = parse(bytes);
                    const nonAscii = encodingCount ? encodingCount(table) : nonAsciiByteCount(bytes);
                    if (nonAscii > 0) {
                        const name = `${resref.toUpperCase()}.${(resourceTypeExt(resType) ?? "").toUpperCase()}`;
                        options.onWarning?.(
                            `${name} holds ${nonAscii} byte(s) outside ASCII; read as windows-1252, which may not be its codepage`,
                        );
                    }
                    entry = { table };
                } catch (error) {
                    const name = `${resref.toUpperCase()}.${(resourceTypeExt(resType) ?? "").toUpperCase()}`;
                    const reason = error instanceof Error ? error.message : String(error);
                    entry = { error: new Error(`Cannot read ${name}: ${reason}`, { cause: error }) };
                }
            }
            cache.set(cacheKey, entry);
        }
        if (entry === null) return undefined;
        if ("error" in entry) throw entry.error;
        return entry.table;
    }

    // WeiDU-style language resolution: EE games keep dialog.tlk under lang/<lang>/, so without an explicit lang
    // the folder is taken from weidu.conf (or the sorted-first lang subdir that has a dialog.tlk). Classic games
    // keep it at the root -> undefined. Feeds both the TLK lookup and the EE-only lang/<lang>/{movies,sounds}.
    const resolvedLang = resolveLangDir(gameDir, baseIdentity.edition, options.lang);

    const folders =
        options.overrideFolders ??
        (options.mode === "engine" ? engineOverrideFolders(resolvedLang) : WEIDU_OVERRIDE_FOLDERS);
    const folderRank = new Map<string, number>(folders.map((f, i) => [f, i]));
    const bifRank = folders.length; // below every override folder

    // Build the resolution tree once: BIF winners at the bottom (last KEY entry wins, per WeiDU), then override
    // folders layered above in priority order. From here on, reads and mutations touch this tree, never disk scans.
    const tree = new Map<string, TreeEntry>();
    const keyOf = (resref: string, type: number): string => `${resref.toUpperCase()}\0${type}`;

    for (const r of key.resources) {
        const k = keyOf(r.resref, r.type);
        const bifSource: Source = {
            kind: "bif",
            bifIndex: r.bifIndex,
            fileIndex: r.fileIndex,
            tilesetIndex: r.tilesetIndex,
            type: r.type,
            rank: bifRank,
        };
        const entry = tree.get(k);
        if (entry) {
            // Last KEY entry wins: replace the earlier BIF source for this key.
            entry.sources = entry.sources.filter((s) => s.kind !== "bif");
            entry.sources.push(bifSource);
        } else {
            tree.set(k, { resref: r.resref.toUpperCase(), type: r.type, sources: [bifSource] });
        }
    }

    // Layer the override folders' loose files over the BIF winners. Shared with `rescan`, which drops this
    // layer and rebuilds it, so both paths derive the tree from disk the same way.
    function scanOverrideFolders(): void {
        folders.forEach((folder, rank) => {
            const dirPath = resolveGamePath(gameDir, folder);
            if (!dirPath) return;
            // A plain file at the folder's name holds no overrides; any other failure would serve the folder's
            // files from the BIF below them without a word, so it is refused.
            const names = ifPresent("list", dirPath, () => fs.readdirSync(dirPath));
            for (const name of names ?? []) {
                const dot = name.lastIndexOf(".");
                if (dot <= 0) continue;
                const type = resourceTypeCode(name.slice(dot + 1));
                if (type === undefined) continue;
                const resref = name.slice(0, dot).toUpperCase();
                const k = keyOf(resref, type);
                const source: Source = { kind: "file", folder, path: path.join(dirPath, name), rank };
                const entry = tree.get(k);
                if (entry) entry.sources.push(source);
                else tree.set(k, { resref, type, sources: [source] });
            }
        });
    }

    function sortSources(): void {
        for (const entry of tree.values()) entry.sources.sort((a, b) => a.rank - b.rank);
    }

    scanOverrideFolders();
    sortSources();

    // Refine the flavour against the live game (override resources + loose files) for the conversions/expansions
    // that the KEY alone can't reveal: EET, SoD, BGT.
    const identity = refineGameFlavour(
        baseIdentity,
        (resref, type) => tree.has(keyOf(resref, type)),
        // Check the game root and, for EE installs, the language folder (movies/data are localized under lang/<x>).
        (relPath) =>
            resolveGamePath(gameDir, relPath) !== undefined ||
            (resolvedLang !== undefined && resolveGamePath(gameDir, `lang/${resolvedLang}/${relPath}`) !== undefined),
    );

    // Memoized on-disk path of a BIF (null = not installed anywhere in the search roots, e.g. a genuinely
    // absent developer archive like PROGTEST.BIF that some KEYs still reference).
    const bifPathCache = new Map<number, string | null>();
    function resolveBifPath(bifIndex: number): string | undefined {
        const cached = bifPathCache.get(bifIndex);
        if (cached !== undefined) return cached ?? undefined;
        const entry = key.bifs[bifIndex];
        // Search each data root (see bifSearchRelRoots) for the biff, first hit wins.
        const resolved = entry
            ? bifRelRoots
                  .map((rel) => resolveGamePath(gameDir, rel ? `${rel}/${entry.name}` : entry.name))
                  .find((p) => p !== undefined)
            : undefined;
        bifPathCache.set(bifIndex, resolved ?? null);
        return resolved;
    }

    function bifFor(bifIndex: number): BifArchive {
        const cached = openBifs.get(bifIndex);
        if (cached) return cached;
        const entry = key.bifs[bifIndex];
        if (!entry) throw new Error(`BIF index ${bifIndex} out of range`);
        const bifPath = resolveBifPath(bifIndex);
        if (!bifPath) {
            // Distinguish the two ways a name fails to resolve: the escaping case is a KEY pointing outside the
            // install, where the file may well exist, so the caller's log should not read as a missing archive.
            throw new Error(
                escapesGameDir(entry.name)
                    ? `Refusing to load BIF outside the game directory: ${entry.name}`
                    : `BIF file not found: ${entry.name}`,
            );
        }
        const failed = failedBifs.get(bifIndex);
        if (failed) throw failed;
        let archive: BifArchive;
        try {
            archive = named(bifPath, () => openBif(fileSource(bifPath)));
        } catch (error) {
            // BIF content is read-only for the game's lifetime, so a refusal stands: every later read rethrows it
            // rather than reopening, and for a compressed archive re-inflating, the same bad file.
            failedBifs.set(bifIndex, error);
            throw error;
        }
        openBifs.set(bifIndex, archive);
        return archive;
    }

    function materialize(source: Source): Uint8Array {
        if (source.kind === "file") return fs.readFileSync(source.path);
        const archive = bifFor(source.bifIndex);
        return source.type === RESOURCE_TYPE_TIS
            ? archive.readTileset(source.tilesetIndex)
            : archive.readFile(source.fileIndex);
    }

    // resType from a number or extension string; throws on an unknown extension.
    function typeCodeOf(type: number | string): number {
        const code = typeof type === "string" ? resourceTypeCode(type) : type;
        if (code === undefined) throw new Error(`Unknown resource extension "${type}"`);
        return code;
    }

    function folderRankOf(folder: string): number {
        const rank = folderRank.get(folder);
        if (rank === undefined) {
            throw new Error(`Folder "${folder}" is not one of the override folders (${folders.join(", ")})`);
        }
        return rank;
    }

    /** Where an auxiliary loose file sits in `override`, or undefined when there is none. */
    function auxFilePath(fileName: string): string | undefined {
        assertPlainName(fileName, "read");
        return resolveGamePath(gameDir, `override/${fileName}`);
    }

    /**
     * The loose file this folder already holds for a resource, or undefined.
     *
     * One definition, read by `write` to reuse an existing file's on-disk case, by `remove` to find what to
     * delete, and by `looseFile` to tell a caller whether a write would replace something. Three answers from
     * one lookup, so a confirmation prompt cannot disagree with the write it is guarding.
     */
    function looseSourceIn(
        resref: string,
        typeCode: number,
        folder: string,
    ): Extract<Source, { kind: "file" }> | undefined {
        const entry = tree.get(keyOf(resref, typeCode));
        return entry?.sources.find(
            (s): s is Extract<Source, { kind: "file" }> => s.kind === "file" && s.folder === folder,
        );
    }

    function resolveTypeCode(resref: string, type?: number | string): number | undefined {
        // No type given: recover it from the KEY (a loose-only resource needs an explicit type).
        if (type === undefined) return key.lookup(resref)?.type;
        const code = typeof type === "string" ? resourceTypeCode(type) : type;
        if (typeof type === "string" && code === undefined) throw new Error(`Unknown resource extension "${type}"`);
        return code;
    }

    /** The source that wins for a resource. `read` and `locate` share it so they cannot disagree. */
    function winningSource(resref: string, type?: number | string): Source | undefined {
        const typeCode = resolveTypeCode(resref, type);
        const entry = typeCode === undefined ? undefined : tree.get(keyOf(resref, typeCode));
        return entry?.sources[0];
    }

    // Shared by the `read` method and the `ids`/`twoDa` table readers. A closure rather than `this.read`, so
    // every member of the returned object reaches its state the same way and none of them depends on being
    // called as a method.
    function readResource(resref: string, type?: number | string): Uint8Array {
        const source = winningSource(resref, type);
        if (source === undefined) {
            const typeCode = resolveTypeCode(resref, type);
            const suffix = typeCode !== undefined ? ` (type 0x${typeCode.toString(16)})` : "";
            throw new Error(`Resource not found: ${resref}${suffix}`);
        }
        return materialize(source);
    }

    return {
        key,
        identity,
        list() {
            const out: GameResourceRef[] = [];
            for (const entry of tree.values()) {
                const winner = entry.sources[0]!;
                out.push({
                    resref: entry.resref,
                    type: entry.type,
                    ext: resourceTypeExt(entry.type),
                    bif:
                        winner.kind === "file"
                            ? `${winner.folder}/${path.basename(winner.path)}`
                            : (key.bifs[winner.bifIndex]?.name ?? ""),
                });
            }
            return out;
        },
        read: readResource,
        canRead(resref, type) {
            const typeCode = typeof type === "string" ? resourceTypeCode(type) : type;
            const entry = typeCode === undefined ? undefined : tree.get(keyOf(resref, typeCode));
            const winner = entry?.sources[0];
            // A loose override wins outright; a biffed winner is readable only if its archive is installed.
            return winner !== undefined && (winner.kind === "file" || resolveBifPath(winner.bifIndex) !== undefined);
        },
        locate(resref, type) {
            const source = winningSource(resref, type);
            if (source === undefined) return;
            if (source.kind === "file") return { kind: "file", path: source.path };
            const archivePath = resolveBifPath(source.bifIndex);
            if (archivePath === undefined) return; // the same absent-archive case canRead reports
            const tileset = source.type === RESOURCE_TYPE_TIS;
            return { kind: "bif", archivePath, entry: tileset ? source.tilesetIndex : source.fileIndex, tileset };
        },
        write(resref, type, bytes, writeOptions) {
            assertPlainName(resref, "write");
            const typeCode = typeCodeOf(type);
            const ext = resourceTypeExt(typeCode);
            if (!ext) throw new Error(`No file extension known for resType 0x${typeCode.toString(16)}`);
            const folder = writeOptions?.folder ?? "override";
            const rank = folderRankOf(folder);
            const k = keyOf(resref, typeCode);
            const entry = tree.get(k) ?? { resref: resref.toUpperCase(), type: typeCode, sources: [] };

            // Reuse the existing loose file's path (preserving its on-disk case) if this folder already holds
            // one for this key; otherwise create a fresh lowercase filename in the (created-if-absent) folder.
            const existing = looseSourceIn(resref, typeCode, folder);
            const targetPath =
                existing !== undefined
                    ? existing.path
                    : path.join(ensureFolder(gameDir, folder), `${resref.toLowerCase()}.${ext}`);

            atomicWriteFileSync(targetPath, bytes);

            const newSource: Source = { kind: "file", folder, path: targetPath, rank };
            entry.sources = [
                ...entry.sources.filter((s) => !(s.kind === "file" && s.folder === folder)),
                newSource,
            ].sort((a, b) => a.rank - b.rank);
            tree.set(k, entry);
        },
        remove(resref, type, removeOptions) {
            const typeCode = typeCodeOf(type);
            const folder = removeOptions?.folder ?? "override";
            folderRankOf(folder); // validates the folder even when nothing is tracked
            const k = keyOf(resref, typeCode);
            const entry = tree.get(k);
            const source = looseSourceIn(resref, typeCode, folder);
            if (!entry || !source) return false;
            fs.rmSync(source.path, { force: true });
            entry.sources = entry.sources.filter((s) => s !== source);
            if (entry.sources.length === 0) tree.delete(k);
            return true;
        },
        rescan() {
            // Drop the whole loose-file layer, then rebuild it from disk. Collect the emptied keys before
            // deleting so the map is not mutated while it is being walked.
            const emptied: string[] = [];
            for (const [k, entry] of tree) {
                entry.sources = entry.sources.filter((s) => s.kind !== "file");
                if (entry.sources.length === 0) emptied.push(k);
            }
            for (const k of emptied) tree.delete(k);
            scanOverrideFolders();
            sortSources();
        },
        looseFile(resref, type, lookupOptions) {
            const folder = lookupOptions?.folder ?? "override";
            folderRankOf(folder); // validates the folder even when nothing is tracked
            return looseSourceIn(resref, typeCodeOf(type), folder)?.path;
        },
        writeAuxFile(fileName, bytes) {
            assertPlainName(fileName, "write");
            const target = path.join(ensureFolder(gameDir, "override"), fileName.toLowerCase());
            atomicWriteFileSync(target, bytes);
            return target;
        },
        auxFile: auxFilePath,
        readAuxFile(fileName) {
            const resolved = auxFilePath(fileName);
            return resolved ? fs.readFileSync(resolved) : undefined;
        },
        tlk(variant = "male") {
            let entry = tlkCache.get(variant);
            if (entry === undefined) {
                // EE keeps the TLKs under lang/<lang>/; classic games keep them at the game root.
                const base = variant === "female" ? "dialogF.tlk" : "dialog.tlk";
                const candidates = [...(resolvedLang ? [`lang/${resolvedLang}/${base}`] : []), base];
                let resolved: string | undefined;
                for (const candidate of candidates) {
                    resolved = resolveGamePath(gameDir, candidate);
                    if (resolved) break;
                }
                entry = resolved
                    ? named(resolved, () => openTlk(fileSource(resolved), { encoding: tlkEncoding }))
                    : null;
                tlkCache.set(variant, entry);
            }
            return entry ?? undefined;
        },
        ids(resref) {
            return cachedTable(idsCache, resref, IDS_RESTYPE, readIdsViews, (table) => table.nonAscii)?.last;
        },
        idsAll(resref) {
            return cachedTable(idsCache, resref, IDS_RESTYPE, readIdsViews, (table) => table.nonAscii)?.all;
        },
        twoDa(resref) {
            return cachedTable(twoDaCache, resref, TWO_DA_RESTYPE, parse2daRowNames);
        },
        twoDaTable(resref) {
            return cachedTable(twoDaTableCache, resref, TWO_DA_RESTYPE, parse2daTable);
        },
        close() {
            for (const archive of openBifs.values()) archive.close();
            openBifs.clear();
            for (const openTlkFile of tlkCache.values()) if (openTlkFile) openTlkFile.close();
            tlkCache.clear();
        },
    };
}

/** Resolve an override folder under `gameDir`, creating it (recursively) if absent; returns its absolute path. */
function ensureFolder(gameDir: string, folder: string): string {
    const existing = resolveGamePath(gameDir, folder);
    if (existing) return existing;
    const created = path.join(gameDir, folder);
    fs.mkdirSync(created, { recursive: true });
    return created;
}
