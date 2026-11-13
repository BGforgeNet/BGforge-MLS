/**
 * Fallout MSG entries as the game loads them, with source ranges shared by indexing and surgical edits.
 * The independent engine differential pins field limits, recovery and numeric keys over real files.
 */

/** One entry as found in the file: its key, the text it holds, and the character range it covers. */
export interface RawEntry {
    /** The entry number as consumers look it up. */
    readonly key: string;
    /** The entry's text, as it reads in the file (newlines inside it kept). */
    readonly source: string;
    /** Offset of the entry's first character (`@` for tra, `{` for msg). */
    readonly start: number;
    /** Offset just past the entry's last character. */
    readonly end: number;
    /**
     * The range an edit of the entry's text replaces. For a tra entry the whole male value, delimiters and any
     * `^` pieces included; for a msg entry the content of the text group, braces excluded.
     */
    readonly valueStart: number;
    readonly valueEnd: number;
    /** Optional lexical reference target for translation formats that support references. */
    readonly refersTo?: string;
}

// ---------------------------------------------------------------------------------------------------------------
// .msg
// ---------------------------------------------------------------------------------------------------------------

/** The game fails a field on reaching this many characters, newlines not counted. */
const MSG_FIELD_LIMIT = 1024;

interface MsgField {
    readonly value: string;
    /** Offset just past the closing `}`. */
    readonly end: number;
}

/** The field whose `{` is at `open`, or undefined where the game would refuse it (unclosed, or too long). */
function readMsgField(text: string, open: number): MsgField | undefined {
    let length = 0;
    for (let i = open + 1; i < text.length; i++) {
        const char = text[i];
        if (char === "}") return { value: text.slice(open + 1, i), end: i + 1 };
        if (char !== "\n" && ++length >= MSG_FIELD_LIMIT) return undefined;
    }
    return undefined;
}

/** The next field after `from`, with nothing between that the game would stop at: a `}` ends the file there. */
function readNextMsgField(text: string, from: number): MsgField | undefined {
    const open = text.indexOf("{", from);
    if (open === -1 || text.slice(from, open).includes("}")) return undefined;
    return readMsgField(text, open);
}

/** The entry number the game reads from a number field: `[+-]?digits`, a lone sign being 0. */
function msgKey(field: string): string | undefined {
    const digits = field.replaceAll("\n", "");
    if (!/^[+-]?\d*$/.test(digits) || digits === "") return undefined;
    return String(Number.parseInt(digits, 10) || 0);
}

/**
 * Every entry the game would load, found wherever it stands. Where the game would refuse a group, the scan
 * goes on from the next `{`, so one damaged entry does not hide the good ones around it.
 */
export function readMsgEntries(text: string): RawEntry[] {
    return readMsgFile(text).entries;
}

/**
 * The entries of `readMsgEntries`, and the offset of the first `{` that no `}` follows: the game reads such a field to
 * the end of the file, so it can only stand after the last `}`.
 */
export function readMsgFile(text: string): { entries: RawEntry[]; unclosedAt: number | undefined } {
    const open = text.indexOf("{", text.lastIndexOf("}") + 1);
    return { entries: scanMsgEntries(text), unclosedAt: open === -1 ? undefined : open };
}

function scanMsgEntries(text: string): RawEntry[] {
    const entries: RawEntry[] = [];
    let pos = 0;
    for (;;) {
        const start = text.indexOf("{", pos);
        if (start === -1) return entries;
        const number = readMsgField(text, start);
        const key = number === undefined ? undefined : msgKey(number.value);
        const audio = number === undefined ? undefined : readNextMsgField(text, number.end);
        const body = audio === undefined ? undefined : readNextMsgField(text, audio.end);
        if (key === undefined || body === undefined) {
            pos = start + 1;
            continue;
        }
        entries.push({
            key,
            source: body.value,
            start,
            end: body.end,
            valueStart: body.end - 1 - body.value.length,
            valueEnd: body.end - 1,
        });
        pos = body.end;
    }
}
