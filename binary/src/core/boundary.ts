/**
 * The boundary between the Rust core built for wasm32 (`crates/formats-ie-wasm`) and its TypeScript hosts: the
 * binary editor's worker, the language server and this package's CLI. One declaration, two implementations: the
 * Rust exports and the TypeScript shim in `./wasm.ts`. A change here changes both, and the smoke test under
 * `binary/test/core/` runs the real module against these types.
 *
 * Conventions:
 *
 * - Raw C ABI, no bindgen glue. The module exports `memory` and takes no imports.
 * - Bytes in: the host calls `alloc(n)`, fills `memory` at the returned address, calls, then `dealloc(p, n)`.
 *   A read-into source can fill the allocation directly. Consuming image opens take ownership instead of dealloc.
 * - Output: one buffer per instance, read through `out_ptr()` and `out_len()`, replaced by the next call. The host
 *   reads it under a checked lease or copies once for retained values. The lease expires before the next core
 *   call or memory growth. Scoped readers must be synchronous and cannot call the core or retain raw views.
 * - Every `core_*` and `doc_*` export returns a `Status`. What the output buffer holds depends on it: on `Refused`
 *   a JSON `Diagnostic[]`, on `BadHandle` and `BadInput` a UTF-8 message, on `Ok` what the export's row says.
 * - Text and JSON cross as UTF-8. A string field's value crosses as its bytes (`chars`), never as text: a resource
 *   reference may hold bytes that are not text.
 * - A document handle is a `u32`: the slot's generation in the high 16 bits, its index in the low 16. Freeing a slot bumps
 *   its generation, so a stale handle fails with `BadHandle` instead of addressing the slot's next document.
 * - Section ids are per format, from `core_info()`: the header is always section 0 with one record; the others
 *   follow the format's topology order (ITM: 1 abilities, 2 effects). Fields are addressed by their spec name.
 * - Single-threaded; the core keeps its state in thread-local cells and never calls back into the host.
 * - TLK handles are monotonic and never reused. Character decoding and search belong to the host.
 *   Open replies contain handle/count u32 and language u16. Range replies contain flags/state u16 and
 *   offset/length u32; state 2 appends JSON diagnostics. Rows use the compact TlkRow transport below.
 *   All compact integers are little-endian. Validation reports every loaded extent; unloaded metadata is a warning.
 *
 * Exports and what `Ok` leaves in the output buffer:
 *
 * | Export                                              | Output on Ok              |
 * | --------------------------------------------------- | ------------------------- |
 * | `alloc(n) -> ptr`, `dealloc(ptr, n)`                | (not a Status call)       |
 * | `out_ptr() -> ptr`, `out_len() -> u32`              | (not a Status call)       |
 * | `core_info()`                                       | JSON `CoreInfo`           |
 * | `doc_open(bytes, len, format, formatLen)`           | JSON `Opened`             |
 * | `doc_create(format, formatLen, records, len)`     | JSON `Opened`             |
 * | `doc_free(h)`                                       | empty                     |
 * | `doc_bytes(h)`                                      | the working bytes, raw    |
 * | `doc_layout(h)`                                     | JSON `Layout`             |
 * | `doc_get(h, section, index, name, nameLen)`         | JSON `Value`              |
 * | `doc_set(h, section, index, name, nameLen, v, vLen)`| empty                     |
 * | `doc_op(h, op, opLen)`                              | JSON `OpResult`           |
 * | `doc_validate(h)`                                   | JSON `Diagnostic[]`       |
 * | `doc_write(h)`                                      | the encoded bytes, raw    |
 * | `doc_replace_bytes(h, bytes, len)`                  | JSON `DocState`           |
 * | `doc_group_begin(h)`, `doc_group_end(h)`            | empty                     |
 * | `doc_undo(h)`, `doc_redo(h)`                        | JSON `DocState`           |
 * | `doc_journal(h)`                                    | JSON `Journal`            |
 * | `doc_mark_saved(h)`                                 | empty                     |
 *
 * Semantics the Rust side guarantees:
 *
 * - `doc_open` refuses only bytes that are not a file of the format at all: wrong signature or version, or shorter
 *   than the header (`Refused`, one `not-format` diagnostic). Everything else opens. A section whose records lie
 *   outside the file is `unreadable` and reported as an error diagnostic; its records cannot be addressed, and
 *   `structureEditable` is false while any section is unreadable. Fields of readable sections stay editable.
 * - `doc_set` refuses with one diagnostic and changes nothing: an unknown field, an index past the count, a
 *   structure or identity field (`readonly`), a value of the wrong kind, out of the codec's range, or a string
 *   longer than the field or not printable ASCII.
 * - `doc_write` re-lays the document out canonically (header, then each section in topology order), recomputes the
 *   derived offsets and counts, and copies every other byte as decoded or set. It refuses with every `error`
 *   diagnostic when any section is unreadable; warnings never block it.
 * - Journal: every successful `doc_set`, `doc_op` and `doc_replace_bytes` outside a group is one undo step; the
 *   calls between `doc_group_begin` and `doc_group_end` are one step. A nested `doc_group_begin` is `BadInput`.
 *   `doc_undo` and `doc_redo` restore the exact working bytes. With nothing to undo or redo they return `Refused`
 *   with an empty array. `dirty` is whether the journal position differs from the one `doc_mark_saved` recorded
 *   (initially the open).
 * - `doc_op` refuses, with the document unchanged, when `structureEditable` is false, a record or owner does not
 *   exist, the effect ranges would stop tiling the effect list, or a count or offset field could not hold the
 *   result.
 */

/** Return value of every `core_*` and `doc_*` export. */
export const Status = {
    /** The call did what its row says; the output buffer holds the row's output. */
    Ok: 0,
    /** The core declined; the output buffer holds a JSON `Diagnostic[]` saying why (empty for undo/redo at an end). */
    Refused: 1,
    /** The handle is freed, stale or never issued; the output buffer holds a UTF-8 message. */
    BadHandle: 2,
    /** An argument did not parse (malformed JSON, an unknown op or format, a nested group); UTF-8 message. */
    BadInput: 3,
} as const;
export type Status = (typeof Status)[keyof typeof Status];

/**
 * The raw export table of the module, as the instance's `exports` presents it. The memory is typed by the one
 * member the hosts read, so this package needs no WebAssembly type library.
 */
export interface CoreExports {
    readonly memory: { readonly buffer: ArrayBuffer };
    alloc(n: number): number;
    dealloc(p: number, n: number): void;
    out_ptr(): number;
    out_len(): number;
    core_info(): Status;
    image_default_palette(): Status;
    /** Consumes both inputs; returns IMG1 with original bytes, source span, BMT1 and metadata offset. */
    image_bam_read(bytes: number, len: number, inner: number, innerLen: number): Status;
    /** Six little-endian u32 handles, with zero for an absent facing; returns FMT1. */
    image_combine(handles: number, len: number): Status;
    image_open(bytes: number, len: number, format: number): Status;
    /** Consumes alloc(len), even on refusal. FRM returns FMT1; selector 6 returns only its u32 source handle. */
    image_open_owned(bytes: number, len: number, format: number): Status;
    /** Consumes both allocations and returns BMT1 with core validation over the inflated bytes. */
    image_open_inflated(bytes: number, len: number, inner: number, innerLen: number): Status;
    image_free(handle: number): Status;
    image_frames(handle: number, indices: number, len: number, knownRevision: number): Status;
    image_source_frames(handle: number): Status;
    image_call(handle: number, options: number, len: number): Status;
    image_encode(bytes: number, len: number, options: number, optionsLen: number): Status;
    image_create(bytes: number, len: number, options: number, optionsLen: number): Status;
    animation_call(bytes: number, len: number, options: number, optionsLen: number): Status;
    text_read(bytes: number, len: number, options: number, optionsLen: number): Status;
    text_format(bytes: number, len: number, options: number, optionsLen: number): Status;
    text_edit(bytes: number, len: number, options: number, optionsLen: number): Status;
    tlk_open(bytes: number, len: number, fileSize: number): Status;
    tlk_range(handle: number, index: number, entry: number, len: number): Status;
    tlk_call(handle: number, operation: number, len: number): Status;
    tlk_load(handle: number, bytes: number, len: number, fileSize: number): Status;
    tlk_rows(handle: number, start: number, count: number): Status;
    tlk_header_size(): number;
    tlk_entry_size(): number;
    tlk_warm(): Status;
    doc_open(bytes: number, len: number, format: number, formatLen: number): Status;
    /** Creates from JSON Records. Raw chars and ownership survive; derived offsets/counts are recomputed. */
    doc_create(format: number, formatLen: number, records: number, len: number): Status;
    doc_free(h: number): Status;
    doc_bytes(h: number): Status;
    doc_layout(h: number): Status;
    doc_get(h: number, section: number, index: number, name: number, nameLen: number): Status;
    doc_set(
        h: number,
        section: number,
        index: number,
        name: number,
        nameLen: number,
        value: number,
        valueLen: number,
    ): Status;
    doc_op(h: number, op: number, opLen: number): Status;
    doc_validate(h: number): Status;
    doc_write(h: number): Status;
    doc_replace_bytes(h: number, bytes: number, len: number): Status;
    doc_group_begin(h: number): Status;
    doc_group_end(h: number): Status;
    doc_undo(h: number): Status;
    doc_redo(h: number): Status;
    doc_journal(h: number): Status;
    doc_mark_saved(h: number): Status;
}

/** `core_info()`: the formats this build serves. */
export interface CoreInfo {
    readonly formats: readonly FormatInfo[];
    /** Exact declarative text specifications compiled into the module. */
    readonly textSpecs: readonly string[];
    /** Exact TLK layout and compatibility declaration compiled into the module. */
    readonly tlkSpec: string;
}

/** Compact open metadata; queries return only requested raw bytes or fields. */
export interface TlkOpened {
    readonly handle: number;
    readonly count: number;
    readonly languageId: number;
}

export interface TlkRead {
    readonly bytes: readonly number[] | null;
    readonly flags: number | null;
    readonly diagnostics: readonly Diagnostic[];
}

/** Checked external byte range and flags; character decoding belongs to the host. */
export interface TlkRangeRead {
    readonly range: readonly [number, number] | null;
    readonly flags: number;
    readonly diagnostics: readonly Diagnostic[];
}

/** Compact row transport: count u32, then flags u16, present u16, size u32 and payload per row. */
export interface TlkRow {
    readonly flags: number;
    readonly bytes: Uint8Array | null;
}

/** Raw words and sound bytes, independent of display decoding. */
export interface TlkEntry {
    readonly flags: number;
    readonly sound: readonly number[];
    readonly volume: number;
    readonly pitch: number;
    readonly offset: number;
    readonly length: number;
}

export interface FormatInfo {
    /** The format id `doc_open` takes: the lowercase extension (`"itm"`). */
    readonly id: string;
    /** Hash of the spec export the tables were generated from (`crates/formats-ie/spec/<id>.json`, `hash`). */
    readonly specHash: string;
    /** Section id == array index; the header is first. */
    readonly sections: readonly SectionInfo[];
}

export interface SectionInfo {
    readonly id: number;
    /** The topology's section name (`"header"`, `"abilities"`, `"effects"`). */
    readonly name: string;
    readonly recordSize: number;
}

/** Where the document's records lie right now. Re-read after every call that returns a `DocState` or `OpResult`. */
export interface Layout {
    /** Section id == array index. */
    readonly sections: readonly Section[];
    /** Formats with a flat effect list: who owns which run of it. Empty for other formats. */
    readonly effectRanges: readonly EffectRange[];
    /** False while any section is unreadable; `doc_op` is refused then. */
    readonly structureEditable: boolean;
}

export type Section =
    | {
          readonly id: number;
          readonly name: string;
          readonly recordSize: number;
          readonly state: "readable";
          /** Byte offset of the first record in the working bytes. The header's is 0. */
          readonly offset: number;
          /** Number of records. The header's is 1. */
          readonly count: number;
      }
    | {
          readonly id: number;
          readonly name: string;
          readonly recordSize: number;
          /** The records lie outside the file; a diagnostic from the open says why. */
          readonly state: "unreadable";
      };

/** A run of the flat effect list and the record that owns it (the header as section 0, index 0). */
export interface EffectRange {
    readonly ownerSection: number;
    readonly ownerIndex: number;
    readonly start: number;
    readonly count: number;
}

export type Severity = "error" | "warning";

/** One finding about a document or one refused call. `code` is the closed set `crates/formats-ie/src/diagnostic.rs` spells. */
export interface Diagnostic {
    readonly severity: Severity;
    readonly code: string;
    readonly message: string;
    /** Absent for a finding about the whole file. */
    readonly path?: DiagnosticPath;
    /** Text resources use source positions instead of record paths. */
    readonly span?: TextSpan;
}

/** End-exclusive decoded-source range. Columns are LSP UTF-16 units; bytes include any XOR prefix. */
export interface TextSpan {
    readonly start: { readonly line: number; readonly character: number };
    readonly end: { readonly line: number; readonly character: number };
    readonly byteStart: number;
    readonly byteEnd: number;
}

/** One policy selects a whole-file projection, never a token or cell query. */
export type TextReadOptions =
    | { readonly format: "tra"; readonly profile: "index" | "document" | "installer" | "compare" }
    | { readonly format: "ids"; readonly profile: "archive" | "animation" }
    | { readonly format: "2da"; readonly profile: "archive" | "editor" }
    | { readonly format: "2da"; readonly profile: "installer"; readonly minColumns: number };

/** Opened text projection. Damaged rows appear in diagnostics beside the readable entries. */
export interface IdsReadResult {
    readonly format: "ids";
    readonly specVersion: number;
    readonly source: { readonly encoding: "windows-1252"; readonly encrypted: boolean; readonly nonAscii: number };
    /** Parallel arrays preserve row order without allocating a JSON pair for each entry. */
    readonly values: readonly number[];
    readonly names: readonly string[];
    readonly diagnostics: readonly Diagnostic[];
}

export interface TwoDaReadResult {
    readonly format: "2da";
    readonly specVersion: number;
    readonly source: {
        readonly encoding: "windows-1252" | "utf-8";
        readonly encrypted: boolean;
        readonly nonAscii: number;
    };
    readonly columns: readonly string[];
    readonly rows: readonly { readonly name: string; readonly cells: readonly string[] }[];
    /** Rows: line, first color column, then UTF-16 start/length pairs. Colors cycle modulo six. */
    readonly tokens: readonly (readonly number[])[];
    readonly entries: string[][];
    readonly diagnostics: readonly Diagnostic[];
}

export type TextReadResult<O extends TextReadOptions = TextReadOptions> = O extends { readonly format: "ids" }
    ? IdsReadResult
    : O extends { readonly format: "tra" }
      ? TraReadResult
      : TwoDaReadResult;

/** Document rows: key, entry, male and reference start/end offsets, then content pairs. */
export interface TraReadResult {
    readonly format: "tra";
    readonly specVersion: number;
    readonly entries: readonly (readonly number[] | Uint32Array)[];
    /** Index packet: count/unclosed header and length-prefixed rows, with four position fields before content pairs. */
    readonly packedIndex?: Uint32Array;
    readonly unclosedAt: number | null;
    readonly diagnostics: readonly {
        readonly code: string;
        readonly severity: "warning";
        readonly message: string;
        readonly start: number;
        readonly end: number;
        readonly span: TextSpan;
    }[];
    readonly details?: readonly {
        readonly kind: "text" | "tlk" | "reference" | "at";
        readonly end: number;
        readonly female: readonly [number, number] | null;
        readonly femaleParts: readonly (readonly [number, number])[];
        readonly sounds: readonly (readonly [number, number])[];
    }[];
    readonly installer?: readonly (readonly [string, number, number])[];
    readonly error?: string;
    /** Comparison slices: kind (0 code, 1 literal content, 2 omitted comment), start and end. */
    readonly comparison?: readonly (readonly [number, number, number])[];
}

/** Whole-file source-copy plan. Kinds: 0 source, 1 literal, 2 message, 3 key. */
export interface TraWritePlan {
    readonly pieces: readonly (readonly [number, number, number])[];
    readonly literals: readonly string[];
    readonly diagnostics: TraReadResult["diagnostics"];
    readonly warning?: string;
    readonly error?: string;
    readonly index?: TraReadResult;
}

export interface TextFormatResult {
    readonly text: string;
    readonly warning?: string;
    readonly diagnostics: readonly Diagnostic[];
}

export interface DiagnosticPath {
    readonly section: number;
    /** Absent for the header or a whole section. */
    readonly index?: number;
    /** Absent for a whole record. */
    readonly field?: string;
}

/** A field's value crossing in either direction. */
export type Value =
    | { readonly kind: "int"; readonly value: number }
    | { readonly kind: "chars"; readonly bytes: readonly number[] }
    | { readonly kind: "ints"; readonly values: readonly number[] };

/** Section arrays of field-name/value maps. Empty creates an empty document; omitted fields use zero except identity. */
export type Records = readonly (readonly Readonly<Record<string, Value>>[])[];

export interface DocState {
    readonly layout: Layout;
    /** Every finding of the (re)read: the open's, or the replaced bytes'. Empty after undo and redo. */
    readonly diagnostics: readonly Diagnostic[];
}

export interface Opened extends DocState {
    readonly handle: number;
}

export interface Journal {
    readonly dirty: boolean;
    readonly canUndo: boolean;
    readonly canRedo: boolean;
}

/**
 * A structure operation. `section` names the records operated on; a child op names the owning record and the
 * child section (ITM: effects owned by the header or an ability). Positions are indexes within the section, or
 * within the owner's range for a child section.
 */
export type Op =
    /** Append a zeroed record to `section`. */
    | { readonly op: "add"; readonly section: number }
    /** Insert a zeroed record at position `at` of `section`. */
    | { readonly op: "insert"; readonly section: number; readonly at: number }
    /** Remove record `index` and, for a record that owns a range, the children it owns. */
    | { readonly op: "remove"; readonly section: number; readonly index: number }
    /** Insert a copy of record `index` right after it, children included. */
    | { readonly op: "duplicate"; readonly section: number; readonly index: number }
    /** Move record `index` to position `to`, within its owner's range for a child section. */
    | { readonly op: "reorder"; readonly section: number; readonly index: number; readonly to: number }
    /** Append a zeroed child record to the owner's range of `section`. */
    | { readonly op: "addChild"; readonly ownerSection: number; readonly ownerIndex: number; readonly section: number }
    /** Insert a zeroed child record at position `at` of the owner's range of `section`. */
    | {
          readonly op: "insertChild";
          readonly ownerSection: number;
          readonly ownerIndex: number;
          readonly section: number;
          readonly at: number;
      };

export interface OpResult {
    readonly layout: Layout;
    /** The flat index, within its section, of the record the op created: add, insert, duplicate, addChild, insertChild. */
    readonly index?: number;
}
