/**
 * The text files a WeiDU mod reads at install time, read as WeiDU reads them: `READ_2DA_ENTRIES_NOW` tables and
 * TRA string files.
 */

import { defaultCore, readInstallerTra } from "@bgforge/binary/core";

/**
 * `READ_2DA_ENTRIES_NOW <name> <minColumns>`: lines split on runs of CR and LF (so blank lines vanish), each line
 * on runs of spaces and tabs, and every line with at least `minColumns` tokens kept, in file order. Nothing is
 * a header and nothing is a comment: a mod that skips row 0 does so itself.
 */
export function read2daEntriesNow(text: string, minColumns: number): string[][] {
    return defaultCore().textRead(text, { format: "2da", profile: "installer", minColumns }).entries;
}

/** One TRA entry's text: the male (or only) string. */
export type Tra = ReadonlyMap<number, string>;

/** The strict installer view, preserving the host text and numeric-key policy. */
export function readTra(text: string): Tra {
    return readInstallerTra(text);
}
