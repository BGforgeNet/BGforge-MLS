/** TRA projections and source-copy writes over the whole-file core boundary. */
import { defaultCore } from "./runtime";
import type { TraReadResult, TraWritePlan } from "./boundary";

/** One indexed entry. Offsets address the original host string in UTF-16 units. */
export interface TraEntry {
    readonly key: string;
    readonly source: string;
    readonly start: number;
    readonly end: number;
    readonly valueStart: number;
    readonly valueEnd: number;
    readonly refersTo?: string;
    readonly line?: number;
    readonly character?: number;
    readonly endLine?: number;
    readonly endCharacter?: number;
}

/** An owned whole-file result, projected directly into the consumer's index. */
export interface TraEntryBatch extends Iterable<TraEntry> {
    visit(
        consume: (
            key: string,
            source: string,
            line: number,
            character: number,
            endLine: number,
            endCharacter: number,
        ) => void,
    ): void;
}

function sourceText(
    text: string,
    row: readonly number[] | Uint32Array,
    at: number,
    length: number,
    firstPart: number,
): string {
    if (length === firstPart + 2) return text.slice(row[at + firstPart]!, row[at + firstPart + 1]!);
    const parts: string[] = [];
    for (let i = at + firstPart; i < at + length; i += 2) parts.push(text.slice(row[i]!, row[i + 1]!));
    return parts.join("");
}

/** Assemble content slices; no syntax is interpreted in the host. */
export function traEntries(text: string, result: TraReadResult): TraEntry[] {
    function entry(row: readonly number[] | Uint32Array, at: number, length: number, positioned: boolean): TraEntry {
        const firstPart = positioned ? 12 : 8;
        const source = sourceText(text, row, at, length, firstPart);
        return {
            key: text.slice(row[at]!, row[at + 1]!),
            source,
            start: row[at + 2]!,
            end: row[at + 3]!,
            valueStart: row[at + 4]!,
            valueEnd: row[at + 5]!,
            refersTo: row[at + 7] === 0 ? undefined : text.slice(row[at + 6]!, row[at + 7]!),
            line: positioned ? row[at + 8]! : undefined,
            character: positioned ? row[at + 9]! : undefined,
            endLine: positioned ? row[at + 10]! : undefined,
            endCharacter: positioned ? row[at + 11]! : undefined,
        };
    }
    if (result.packedIndex) {
        const packed = result.packedIndex;
        const entries: TraEntry[] = [];
        for (let offset = 2; offset < packed.length;) {
            const length = packed[offset++]!;
            entries.push(entry(packed, offset, length, true));
            offset += length;
        }
        return entries;
    }
    return result.entries.map((row) => entry(row, 0, row.length, false));
}

export function readTraFile(text: string): { entries: TraEntry[]; unclosedAt: number | undefined } {
    const read = defaultCore().textRead(text, { format: "tra", profile: "index" });
    const entries = traEntries(text, read).map(
        ({ line: _line, character: _character, endLine: _endLine, endCharacter: _endCharacter, ...entry }) => entry,
    );
    return { entries, unclosedAt: read.unclosedAt ?? undefined };
}

/** Project the complete index with no token calls across the boundary. */
export function readTraEntries(text: string): TraEntryBatch {
    const read = defaultCore().textRead(text, { format: "tra", profile: "index" });
    const packed = read.packedIndex;
    if (!packed) throw new Error("TRA index returned no offset packet");
    return {
        [Symbol.iterator]: () => traEntries(text, read)[Symbol.iterator](),
        visit: (consume) => {
            for (let offset = 2; offset < packed.length;) {
                const length = packed[offset++]!;
                consume(
                    text.slice(packed[offset]!, packed[offset + 1]!),
                    sourceText(text, packed, offset, length, 12),
                    packed[offset + 8]!,
                    packed[offset + 9]!,
                    packed[offset + 10]!,
                    packed[offset + 11]!,
                );
                offset += length;
            }
        },
    };
}

function assemble(text: string, plan: TraWritePlan, messages: readonly (readonly [string, string])[] = []): string {
    if (plan.error) throw new Error(plan.error);
    return plan.pieces
        .map(([kind, start, end]) => {
            switch (kind) {
                case 0:
                    return text.slice(start, end);
                case 1:
                    return plan.literals[start]!;
                case 2:
                    return messages[start]![1];
                case 3:
                    return messages[start]![0];
                default:
                    throw new Error(`Unknown TRA output fragment ${kind}`);
            }
        })
        .join("");
}

export function editTraEntries(
    text: string,
    messages: Record<string, string>,
    mode: "rewrite" | "append" | "update",
): string {
    const pairs = Object.entries(messages);
    return assemble(text, defaultCore().textEdit(text, { mode, messages: pairs }), pairs);
}

export function rewriteTraEntries(text: string, messages: Record<string, string>): string {
    return editTraEntries(text, messages, "rewrite");
}
export function appendTraEntries(text: string, messages: Record<string, string>): string {
    return editTraEntries(text, messages, "append");
}
export function updateTraEntries(text: string, messages: Record<string, string>): string {
    return editTraEntries(text, messages, "update");
}

/** A save receives both its output and refreshed index from one core call. */
export function updateTraFile(text: string, messages: Record<string, string>): { text: string; entries: TraEntry[] } {
    const pairs = Object.entries(messages);
    const plan = defaultCore().textEdit(text, { mode: "update", messages: pairs });
    const updated = assemble(text, plan, pairs);
    if (!plan.index) throw new Error("TRA edit returned no index");
    return { text: updated, entries: traEntries(updated, plan.index) };
}

export function formatTraText(text: string): { text: string; warning?: string } {
    const plan = defaultCore().textFormat(text, { format: "tra", profile: "editor" });
    return plan.warning ? { text, warning: plan.warning } : { text: assemble(text, plan) };
}

export function readInstallerTra(text: string): ReadonlyMap<number, string> {
    const read = defaultCore().textRead(text, { format: "tra", profile: "installer" });
    if (read.error) throw new Error(read.error);
    return new Map(read.installer?.map(([key, start, end]) => [Number(key), text.slice(start, end)]));
}
