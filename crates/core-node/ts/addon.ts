// Loads the Node-API addon `pnpm core-node:build` puts beside this directory, and types its exports.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

export interface Finding {
    readonly severity: "error" | "warning";
    readonly code: string;
    readonly path?: string | null;
    readonly message: string;
}

/** A creature item and where it goes, as WeiDU's `ADD_CRE_ITEM` takes them. */
export interface NativeItemPlacement {
    readonly resref: string;
    readonly charges: readonly number[];
    readonly flags: number;
    readonly slots: readonly number[];
    readonly equip: boolean;
    readonly twoHanded: boolean;
}

export interface Refusal {
    readonly resref: string;
    readonly type: number;
    readonly message: string;
}

/**
 * One open install in the addon. `record` is a record kind of the document's format: ITM 0 header, 1 ability, 2
 * effect; CRE 0 header, 1 known spell, 2 memorization record, 3 memorized spell, 4 effect, 5 item; ARE 0 header, 1
 * container, 2 item; STO 0 header, 1 item for sale.
 */
export interface NativeCore {
    readonly gameDir: string;
    list(ext: string): string[];
    exists(resref: string, ext: string): boolean;
    read(resref: string, ext: string): Buffer;
    openDoc(resref: string, ext: string): number;
    close(handle: number): void;
    getInt(handle: number, record: number, index: number, field: string): number;
    getText(handle: number, record: number, index: number, field: string): string;
    getInts(handle: number, record: number, index: number, field: string): number[];
    setInt(handle: number, record: number, index: number, field: string, value: number): void;
    setText(handle: number, record: number, index: number, field: string, value: string): void;
    setInts(handle: number, record: number, index: number, field: string, value: number[]): void;
    count(handle: number, record: number): number;
    removeAbility(handle: number, index: number): void;
    removeEffect(handle: number, index: number): void;
    addEffect(handle: number, ability?: number): number;
    creSlot(handle: number, slot: number): number;
    creSetSlot(handle: number, slot: number, value: number): void;
    creRemoveItem(handle: number, index: number): void;
    creAddItem(handle: number, placement: NativeItemPlacement): number;
    creReplaceItem(handle: number, placement: NativeItemPlacement): number;
    removeItem(handle: number, index: number): void;
    containerItems(handle: number, container: number): number[];
    validate(handle: number): Finding[];
    commit(handle: number): boolean;
    stageBytes(resref: string, ext: string, bytes: Uint8Array): void;
    tlkAppend(text: Uint8Array): number;
    keyDisable(resref: string, ext: string): number;
    stagedCount(): number;
    stagedBytes(resref: string, ext: string): Buffer | null;
    stageRawForTest(resref: string, ext: string, bytes: Uint8Array): void;
    validateStaged(): Refusal[];
    stagedFindings(): Finding[];
    place(backupDir: string, component: number, failAfter?: number): number;
}

export interface Addon {
    readonly Core: { open(gameDir: string, schemaHash: string): NativeCore };
    schemaHash(): string;
    creCanonical(bytes: Uint8Array): Buffer;
    panicForTest(): void;
}

export const ADDON_PATH = path.resolve(import.meta.dirname, "../core-node.node");

export function loadAddon(): Addon {
    if (!fs.existsSync(ADDON_PATH)) throw new Error(`${ADDON_PATH} is absent: build it with \`pnpm core-node:build\``);
    // `require` of a native module is untyped; this interface is the binding's hand-kept view of
    // crates/core-node/src/lib.rs, and test/core-node.test.ts calls the members the mods rely on.
    return createRequire(import.meta.url)(ADDON_PATH) as Addon;
}
