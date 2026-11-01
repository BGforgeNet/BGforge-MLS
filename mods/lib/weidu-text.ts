/**
 * The text files a WeiDU mod reads at install time, read as WeiDU reads them: `READ_2DA_ENTRIES_NOW` tables and
 * TRA string files.
 */

/**
 * `READ_2DA_ENTRIES_NOW <name> <minColumns>`: lines split on runs of CR and LF (so blank lines vanish), each line
 * on runs of spaces and tabs, and every line with at least `minColumns` tokens kept, in file order. Nothing is
 * a header and nothing is a comment: a mod that skips row 0 does so itself.
 */
export function read2daEntriesNow(text: string, minColumns: number): string[][] {
    const rows: string[][] = [];
    for (const line of text.split(/[\r\n]+/)) {
        const tokens = line.split(/[ \t]+/).filter((t) => t !== "");
        if (tokens.length >= minColumns) rows.push(tokens);
    }
    return rows;
}

/** One TRA entry's text: the male (or only) string. */
export type Tra = ReadonlyMap<number, string>;

const DELIMITED: readonly [string, string][] = [
    ["~~~~~", "~~~~~"],
    ["~", "~"],
    ['"', '"'],
    ["%", "%"],
];

/**
 * A TRA file: `@<n> = <string> [<sound>] [<female string> [<sound>]]`, strings delimited by `~`, `"`, `%` or
 * `~~~~~`, with `//` and `/* *\/` comments between entries. The female variant and sounds are read past; a
 * malformed entry throws with its offset.
 */
export function readTra(text: string): Tra {
    const out = new Map<number, string>();
    let i = 0;
    const skip = () => {
        for (;;) {
            while (i < text.length && /\s/.test(text[i] as string)) i++;
            if (text.startsWith("//", i)) {
                const end = text.indexOf("\n", i);
                i = end === -1 ? text.length : end + 1;
            } else if (text.startsWith("/*", i)) {
                const end = text.indexOf("*/", i + 2);
                if (end === -1) throw new Error(`TRA: unterminated comment at ${i}`);
                i = end + 2;
            } else {
                return;
            }
        }
    };
    const string = (): string | undefined => {
        for (const [open, close] of DELIMITED) {
            if (!text.startsWith(open, i)) continue;
            const end = text.indexOf(close, i + open.length);
            if (end === -1) throw new Error(`TRA: unterminated ${open} string at ${i}`);
            const value = text.slice(i + open.length, end);
            i = end + close.length;
            return value;
        }
        return undefined;
    };
    const sound = () => {
        skip();
        if (text[i] !== "[") return;
        const end = text.indexOf("]", i);
        if (end === -1) throw new Error(`TRA: unterminated sound at ${i}`);
        i = end + 1;
    };
    for (skip(); i < text.length; skip()) {
        const head = /^@(-?\d+)\s*=\s*/.exec(text.slice(i, i + 32));
        if (head === null) throw new Error(`TRA: expected @<number> = at ${i}`);
        i += head[0].length;
        const value = string();
        if (value === undefined) throw new Error(`TRA: @${head[1]} has no string at ${i}`);
        sound();
        skip();
        if (string() !== undefined) sound();
        out.set(Number(head[1]), value);
    }
    return out;
}
