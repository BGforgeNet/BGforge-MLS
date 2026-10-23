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

export interface Refusal {
    readonly resref: string;
    readonly type: number;
    readonly message: string;
}

/** One open install in the addon; `record` is 0 for the header, 1 for an ability, 2 for an effect. */
export interface NativeCore {
    readonly gameDir: string;
    list(ext: string): string[];
    read(resref: string, ext: string): Buffer;
    openItm(resref: string): number;
    close(handle: number): void;
    getInt(handle: number, record: number, index: number, field: string): number;
    getText(handle: number, record: number, index: number, field: string): string;
    getInts(handle: number, record: number, index: number, field: string): number[];
    setInt(handle: number, record: number, index: number, field: string, value: number): void;
    setText(handle: number, record: number, index: number, field: string, value: string): void;
    setInts(handle: number, record: number, index: number, field: string, value: number[]): void;
    count(handle: number, record: 1 | 2): number;
    removeAbility(handle: number, index: number): void;
    removeEffect(handle: number, index: number): void;
    addEffect(handle: number, ability?: number): number;
    validate(handle: number): Finding[];
    commit(handle: number): boolean;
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
    panicForTest(): void;
}

export const ADDON_PATH = path.resolve(import.meta.dirname, "../core-node.node");

export function loadAddon(): Addon {
    if (!fs.existsSync(ADDON_PATH)) throw new Error(`${ADDON_PATH} is absent: build it with \`pnpm core-node:build\``);
    // `require` of a native module is untyped; this interface is the binding's hand-kept view of
    // crates/core-node/src/lib.rs, and test/core-node.test.ts calls every member it relies on.
    return createRequire(import.meta.url)(ADDON_PATH) as Addon;
}
