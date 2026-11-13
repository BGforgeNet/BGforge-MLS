/** Surgical Fallout MSG edits, preserving fields and untouched source text. */
import { readMsgEntries, readMsgFile } from "./translation-entry-readers";

/** Apply replacements from the end so earlier source offsets remain valid. */
function applyEdits(text: string, edits: Array<{ start: number; end: number; with: string }>): string {
    let out = text;
    for (const edit of edits.toSorted((a, b) => b.start - a.start)) {
        out = out.slice(0, edit.start) + edit.with + out.slice(edit.end);
    }
    return out;
}

/** Replace only the text group of existing MSG entries. */
export function rewriteMsgEntries(msgText: string, messages: Record<string, string>): string {
    const edits: Array<{ start: number; end: number; with: string }> = [];
    for (const entry of readMsgEntries(msgText)) {
        const next = Object.hasOwn(messages, entry.key) ? messages[entry.key] : undefined;
        if (next !== undefined) edits.push({ start: entry.valueStart, end: entry.valueEnd, with: next });
    }
    return applyEdits(msgText, edits);
}

/** Append absent MSG ids in input order, refusing additions inside an unclosed field. */
export function appendMsgEntries(msgText: string, entries: Record<string, string>): string {
    const { entries: found, unclosedAt } = readMsgFile(msgText);
    const present = new Set(found.map((entry) => entry.key));
    const additions = Object.entries(entries).filter(([id]) => !present.has(id));
    if (additions.length === 0) return msgText;
    if (unclosedAt !== undefined) {
        const line = msgText.slice(0, unclosedAt).split("\n").length;
        throw new Error(`line ${line} opens a field that never closes; close it before adding entries`);
    }
    const base = msgText.length > 0 && !msgText.endsWith("\n") ? msgText + "\n" : msgText;
    return base + additions.map(([id, text]) => `{${id}}{}{${text}}\n`).join("");
}
