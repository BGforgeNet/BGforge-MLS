/** File ownership, character decoding and search over Rust TLK wire records. */
import { defaultCore } from "../core/runtime";
import type { Diagnostic } from "../core/boundary";
import { decodeWindows1252 } from "../byte-text";
import { bufferSource, type ByteSource } from "./byte-source";

export interface TlkMatch {
    readonly strref: number;
    readonly text: string;
}
export interface TlkSearchOptions {
    limit?: number;
}
export interface TlkOptions {
    /** Explicit WHATWG label; omitted uses strict UTF-8 then Windows-1252 per entry. */
    encoding?: string;
}
export interface Tlk {
    readonly count: number;
    readonly languageId: number;
    /** NUL-trimmed text, empty for a no-text entry, absent for an invalid or unreadable strref. */
    get(strref: number): string | undefined;
    /** Case-insensitive hits in strref order; first construction yields every 2,048 entries. */
    search(query: string, options?: TlkSearchOptions): Promise<TlkMatch[]>;
    /** Checks all raw entry extents without replacing the opened table. */
    validate(): readonly Diagnostic[];
    close(): void;
}
const strictUtf8 = new TextDecoder("utf-8", { fatal: true });
type Decoder = InstanceType<typeof TextDecoder>;
const decoders = new Map<string, Decoder>();
function decoderFor(label: string): Decoder {
    let decoder = decoders.get(label);
    if (!decoder) {
        decoder = new TextDecoder(label);
        decoders.set(label, decoder);
    }
    return decoder;
}
function decodeString(bytes: Uint8Array, decoder: Decoder | undefined): string {
    let text: string;
    if (decoder) text = decoder.decode(bytes);
    else {
        try {
            text = strictUtf8.decode(bytes);
        } catch {
            text = decodeWindows1252(bytes);
        }
    }
    const nul = text.indexOf("\0");
    return nul === -1 ? text : text.slice(0, nul);
}
const yieldToLoop = (): Promise<void> =>
    new Promise((resolve) => {
        setTimeout(resolve, 0);
    });

/** Opens an immutable source. Rust owns its header, entries, flags, extents and diagnostics. */
export function openTlk(source: ByteSource, options: TlkOptions = {}): Tlk {
    const state = (() => {
        try {
            const core = defaultCore();
            const { headerBytes, entryBytes } = core.tlkLayout;
            const opened = core.openTlk(source.read(0, Math.min(headerBytes, source.size)), source.size);
            if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
            try {
                return {
                    doc: opened.value,
                    headerBytes,
                    entryBytes,
                    decoder: options.encoding === undefined ? undefined : decoderFor(options.encoding),
                };
            } catch (error) {
                opened.value.free();
                throw error;
            }
        } catch (error) {
            source.close();
            throw error;
        }
    })();
    const { doc, headerBytes, entryBytes, decoder } = state;
    const count = doc.count;
    let closed = false;
    let full = false;
    let building: Promise<void> | undefined;
    const strings = new Map<number, string>();
    let allText: (string | undefined)[] = [];
    let allLower: (string | undefined)[] = [];
    function ensureOpen(): void {
        if (closed) throw new Error("TLK source is closed");
    }
    async function build(): Promise<void> {
        ensureOpen();
        doc.load(source.read(0, source.size));
        full = true;
        await yieldToLoop();
        ensureOpen();
        const text: (string | undefined)[] = [];
        const lower: (string | undefined)[] = [];
        for (let start = 0; start < doc.count; start += 2048) {
            if (start > 0) {
                // oxlint-disable-next-line no-await-in-loop
                await yieldToLoop();
                ensureOpen();
            }
            const rows = doc.rows(start, 2048);
            if (rows.length === 0) break;
            for (const row of rows) {
                const decoded =
                    (row.flags & 1) !== 0 && row.bytes !== null && row.bytes.length !== 0
                        ? decodeString(row.bytes, decoder)
                        : undefined;
                text.push(decoded);
                lower.push(decoded?.toLowerCase());
            }
        }
        allText = text;
        allLower = lower;
    }
    function resolve(strref: number): string | undefined {
        ensureOpen();
        let bytes: Uint8Array;
        if (full) {
            const row = doc.get(strref);
            if (row.flags === null) return;
            if ((row.flags & 1) === 0) bytes = new Uint8Array();
            else if (row.bytes === null) return;
            else bytes = Uint8Array.from(row.bytes);
        } else {
            const offset = headerBytes + entryBytes * strref;
            const entry = source.read(
                Math.min(offset, source.size),
                Math.min(entryBytes, Math.max(0, source.size - offset)),
            );
            const result = doc.range(strref, entry);
            if (result.range === null) return;
            bytes = result.range[1] === 0 ? new Uint8Array() : source.read(result.range[0], result.range[1]);
        }
        const text = decodeString(bytes, decoder);
        strings.set(strref, text);
        return text;
    }
    return {
        count: doc.count,
        languageId: doc.languageId,
        get(strref) {
            if (!Number.isInteger(strref) || strref < 0 || strref >= count) return;
            const cached = strings.get(strref);
            return cached === undefined ? resolve(strref) : cached;
        },
        async search(query, searchOptions = {}) {
            ensureOpen();
            building ??= build();
            await building;
            ensureOpen();
            const limit = searchOptions.limit ?? 100;
            const needle = query.toLowerCase();
            const hits: TlkMatch[] = [];
            for (let strref = 0; strref < allLower.length && hits.length < limit; strref++) {
                const folded = allLower[strref];
                if (folded === undefined || folded === "") continue;
                if (folded.includes(needle)) hits.push({ strref, text: allText[strref]! });
            }
            return hits;
        },
        validate() {
            ensureOpen();
            if (!full)
                return doc.load(
                    source.read(0, Math.min(source.size, headerBytes + entryBytes * doc.count)),
                    source.size,
                );
            return doc.validate();
        },
        close() {
            if (closed) return;
            closed = true;
            strings.clear();
            allText = [];
            allLower = [];
            doc.free();
            source.close();
        },
    };
}
/** Opens bytes with the same display policy as a file-backed source. */
export function parseTlk(bytes: Uint8Array, options: TlkOptions = {}): Tlk {
    return openTlk(bufferSource(bytes), options);
}
