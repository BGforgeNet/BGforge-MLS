/**
 * The TypeScript shim over the Rust core's raw exports, as `./boundary.ts` declares them: it fills input blocks
 * in module memory and reads output in place, under a lease, or through one owned copy for retained values.
 * Each `Status` becomes a value, an `Outcome` or a thrown `CoreError`.
 *
 * A refusal is normal flow (bytes that are not the format, a value the field does not take, nothing to undo), so
 * it comes back as `ok: false` with the core's diagnostics. `BadHandle` and `BadInput` mean the host called wrongly
 * and throw `CoreError`.
 */
import {
    Status,
    type CoreExports,
    type CoreInfo,
    type Diagnostic,
    type DocState,
    type Journal,
    type Layout,
    type Op,
    type OpResult,
    type Opened,
    type Records,
    type TextReadOptions,
    type TextReadResult,
    type TextFormatResult,
    type TraWritePlan,
    type TraReadResult,
    type Value,
    type TlkOpened,
    type TlkRead,
    type TlkEntry,
    type TlkRangeRead,
    type TlkRow,
} from "./boundary";
import type { ImageMetadata, ImageEncode, ImageOperation } from "./image";
import type { AnimationOperation } from "./animation";

/** What a call that the core may refuse returns: its value, or the diagnostics saying why it was refused. */
export type Outcome<T> =
    | { readonly ok: true; readonly value: T }
    | { readonly ok: false; readonly diagnostics: readonly Diagnostic[] };

/**
 * A call the core could not act on: a dead handle or an argument that did not parse (`status` says which, the
 * message is the core's), or a refusal where the caller has no outcome to receive it (a `get` of an unknown field).
 */
export class CoreError extends Error {
    readonly status: Status;

    constructor(status: Status, message: string) {
        super(message);
        this.name = "CoreError";
        this.status = status;
    }
}

/** Fills an exact wasm allocation synchronously, for example with a complete disk read. */
export interface CoreSource {
    readonly byteLength: number;
    /** Fill every byte. Do not retain the target, await, or call the core. Throw on a short read. */
    readInto(target: Uint8Array): void;
}

/** Read-only borrowed output, valid until another core call or memory growth. Never cache or mutate its views. */
export interface CoreLease {
    /** Checks the lifetime before exposing the current typed view. */
    readonly bytes: Uint8Array;
    /** One owned copy for a value that must survive the lease. */
    copy(): Uint8Array;
    /** Read synchronously with reentrant core calls blocked. Raw views must not escape the reader. */
    read<T>(read: (bytes: Uint8Array) => T): T;
}

/** One instance of the core module. Its documents live in the instance and die with it. */
export interface Core {
    /** Engine declarations and set semantics in one call over packed resource bytes. */
    animationCall<T>(bytes: Uint8Array, options: AnimationOperation): T;
    animationBytes(bytes: Uint8Array, options: AnimationOperation): Uint8Array;
    imageOpenInflated(bytes: Uint8Array | CoreSource, inner: Uint8Array | CoreSource): Outcome<ImageMetadata>;
    imageBamRead(
        bytes: Uint8Array,
        inner?: Uint8Array,
    ): { packet: Uint8Array; source: Uint8Array; metadata: ImageMetadata };
    /** Full IMG1 packet, including source and table spans, borrowed until the next call. */
    imageBamReadLease(bytes: Uint8Array | CoreSource, inner?: Uint8Array | CoreSource): CoreLease;
    imageDefaultPalette(): Uint8Array;
    imageCombine(handles: readonly (number | null)[]): ImageMetadata;
    imageFrmSource(bytes: Uint8Array): number;
    imageOpen(
        bytes: Uint8Array | CoreSource,
        format: "frm" | "pal" | "png" | "directory" | "fallout-palette" | "bam" | "bmp",
        /** Synchronous host inflate over the filled input. Return owned bytes, or undefined for an uncompressed source. */
        inflate?: (bytes: Uint8Array) => Uint8Array | undefined,
    ): Outcome<ImageMetadata>;
    imageCreate(bytes: Uint8Array, options: ImageEncode): ImageMetadata;
    imageFrames(handle: number, indices: readonly number[], knownRevision?: number): Uint8Array;
    imageFramesLease(handle: number, indices: readonly number[], knownRevision?: number): CoreLease;
    withImageSourceFrames<T>(handle: number, read: (packet: Uint8Array) => T): T;
    withImageFrames<T>(
        handle: number,
        indices: readonly number[],
        read: (packet: Uint8Array) => T,
        knownRevision?: number,
    ): T;
    imageCall<T>(handle: number, operation: ImageOperation): T;
    imageData(
        handle: number,
        operation: { readonly op: "raw-frame"; readonly index: number } | { readonly op: "inner-bytes" | "raw-frames" },
    ): Uint8Array;
    imageBytes(handle: number): Uint8Array;
    imageFree(handle: number): void;
    imageEncode(bytes: Uint8Array, options: ImageEncode): Uint8Array;
    /** Opens whole TLK bytes, or a prefix backed by fileSize. Only an invalid file identity refuses. */
    openTlk(bytes: Uint8Array, fileSize?: number): Outcome<CoreTlk>;
    readonly tlkLayout: { readonly headerBytes: number; readonly entryBytes: number };
    /** The formats this build serves. */
    info(): CoreInfo;
    /** A complete text file in one call, including recoverable source diagnostics. */
    textRead<O extends TextReadOptions>(
        input: O extends
            | { readonly format: "tra" }
            | { readonly format: "2da"; readonly profile: "editor" | "installer" }
            ? Uint8Array | string
            : Uint8Array,
        options: O,
    ): TextReadResult<O>;
    /** UTF-8 transport: 2DA diagnoses unpaired surrogates; TRA plans preserve original host code units. */
    textFormat<O extends { readonly format: "tra" | "2da"; readonly profile: "editor" }>(
        text: string,
        options: O,
    ): O extends { readonly format: "tra" } ? TraWritePlan : TextFormatResult;
    /** One surgical operation over the file; messages remain available to host source slicing. */
    textEdit(
        text: string,
        options: {
            readonly mode: "rewrite" | "append" | "update";
            readonly messages: readonly (readonly [string, string])[];
        },
    ): TraWritePlan;
    /** Opens `bytes` as a document of `format` (a `FormatInfo.id`); refused only for bytes that are not the format. */
    open(bytes: Uint8Array, format: string): Outcome<CoreDoc>;
    /** Constructs wire records, preserving raw chars. Refuses wrong shapes, widths, identity or oversized data. */
    create(format: string, records?: Records): Outcome<CoreDoc>;
}

/** One TLK wire table. Its owned bytes die with free(); hosts own decoding and search caches. */
export interface CoreTlk {
    readonly count: number;
    readonly languageId: number;
    /** Findings in the currently loaded metadata, computed on access. */
    readonly openDiagnostics: readonly Diagnostic[];
    get(index: number): TlkRead;
    entry(index: number): TlkEntry | null;
    range(index: number, entry?: Uint8Array): TlkRangeRead;
    load(bytes: Uint8Array, fileSize?: number): Diagnostic[];
    /** Returns at most 2,048 raw entries for host decoding and search construction. */
    rows(start: number, count: number): TlkRow[];
    validate(): Diagnostic[];
    bytes(): Uint8Array;
    encode(): Outcome<Uint8Array>;
    append(bytes: Uint8Array): number;
    free(): void;
}

/** An open document. Every call but `free` throws `CoreError` with `Status.BadHandle` once it is freed. */
export interface CoreDoc {
    readonly handle: number;
    /** Every finding of the open. */
    readonly openDiagnostics: readonly Diagnostic[];
    /** Layout returned by the open, before any edits. Use layout() for the current state. */
    readonly openLayout: Layout;
    layout(): Layout;
    /** A copy of the working bytes. */
    bytes(): Uint8Array;
    /** A field of record `index` of `section`, by spec name; throws `CoreError` with `Status.Refused` when the core declines. */
    get(section: number, index: number, name: string): Value;
    set(section: number, index: number, name: string, value: Value): Outcome<void>;
    op(op: Op): Outcome<OpResult>;
    validate(): Diagnostic[];
    /** The document encoded canonically. */
    write(): Outcome<Uint8Array>;
    replaceBytes(bytes: Uint8Array): Outcome<DocState>;
    /** Runs `body` as one undo step; the group closes whether `body` returns or throws. */
    group<T>(body: () => T): T;
    undo(): Outcome<DocState>;
    redo(): Outcome<DocState>;
    journal(): Journal;
    markSaved(): void;
    /** Frees the document in the core; a second call does nothing. */
    free(): void;
}

/** Bytes of a module to compile, or a module a host already compiled; this package has no type for the latter. */
type ModuleSource = ArrayBuffer | ArrayBufferView | object;

/** The members of the `WebAssembly` global the shim calls. */
interface WebAssemblyApi {
    Module: new (bytes: ArrayBuffer | ArrayBufferView) => object;
    Instance: new (module: object, imports: object) => { readonly exports: object };
    compile(bytes: ArrayBuffer | ArrayBufferView): Promise<object>;
    instantiate(module: object, imports: object): Promise<{ readonly exports: object }>;
}

/** Synchronous construction for the synchronous BinaryParser API. */
export function instantiateCoreSync(bytes: Uint8Array): Core {
    const api = webAssembly();
    const instance = new api.Instance(new api.Module(bytes), {});
    // The bundled module is built from the exports the boundary declares.
    return createCore(instance.exports as CoreExports);
}

/**
 * The `WebAssembly` global, typed by the members used: this package's `lib` carries no WebAssembly declarations,
 * and every host it runs in (Node, a browser or a worker) provides the global.
 */
function webAssembly(): WebAssemblyApi {
    return (globalThis as unknown as { readonly WebAssembly: WebAssemblyApi }).WebAssembly;
}

/** Compiles the module when given bytes and instantiates it with no imports, which is all the core takes. */
export async function instantiateCore(module: ModuleSource): Promise<Core> {
    const api = webAssembly();
    const compiled = module instanceof ArrayBuffer || ArrayBuffer.isView(module) ? await api.compile(module) : module;
    const instance = await api.instantiate(compiled, {});
    // The module is the core's build, so its export table is the one the boundary declares; a module missing an
    // export fails at the first call to it.
    return createCore(instance.exports as CoreExports);
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The output as the JSON type the boundary declares for this call's reply. */
function parseJson<T>(out: Uint8Array): T {
    // The core serializes each reply from its declared type; the smoke test pins those shapes.
    return JSON.parse(decoder.decode(out)) as T;
}

function imageMetadata(reply: Uint8Array): ImageMetadata {
    if (
        reply.length >= 4 &&
        new DataView(reply.buffer, reply.byteOffset, reply.byteLength).getUint32(0, true) === 0x31544d42
    )
        return bamMetadata(reply);
    if (
        reply.length < 4 ||
        new DataView(reply.buffer, reply.byteOffset, reply.byteLength).getUint32(0, true) !== 0x31544d46
    )
        return parseJson<ImageMetadata>(reply);
    // Lazy tables must outlive the output allocation and any later growth of module memory.
    const out = new Uint8Array(reply);
    const view = new DataView(out.buffer);
    if (view.getUint32(4, true) !== 1) throw new Error("Unsupported FRM table packet version");
    const word = (at: number): number => view.getUint32(at, true);
    const signed = (at: number): number => view.getInt32(at, true);
    const frameCount = word(20);
    const readFrames = () =>
        Array.from({ length: frameCount }, (_, i) => {
            const at = 100 + i * 28;
            return {
                width: word(at),
                height: word(at + 4),
                offsetX: signed(at + 8),
                offsetY: signed(at + 12),
                readable: word(at + 16) !== 0,
                start: word(at + 20),
                length: word(at + 24),
            };
        });
    let cursor = 100 + frameCount * 28;
    const sequences = Array.from({ length: 6 }, (_, d) =>
        Array.from({ length: word(28 + d * 4) }, () => {
            const index = word(cursor);
            cursor += 4;
            return index;
        }),
    );
    return {
        handle: word(8),
        format: "frm",
        model: "indexed",
        fps: word(12),
        actionFrame: word(16),
        directionX: Array.from({ length: 6 }, (_, i) => signed(52 + i * 4)),
        directionY: Array.from({ length: 6 }, (_, i) => signed(76 + i * 4)),
        frameTable: new DataView(out.buffer, out.byteOffset + 100, frameCount * 28),
        get frames() {
            const frames = readFrames();
            Object.defineProperty(this, "frames", { value: frames, enumerable: true });
            return frames;
        },
        sequences,
        paletteRevision: 0,
        diagnostics: word(24) ? parseJson<ImageMetadata["diagnostics"]>(out.subarray(cursor, cursor + word(24))) : [],
    };
}
function bamMetadata(reply: Uint8Array, owned = false): ImageMetadata {
    return new BamMetadata(reply, owned);
}
class BamMetadata implements ImageMetadata {
    readonly format = "bam";
    readonly model = "indexed";
    readonly fps = 15;
    readonly frameTable: DataView;
    private readonly bytes: Uint8Array;
    private readonly view: DataView;
    private projectedFrames: ImageMetadata["frames"] | undefined;
    private projectedSequences: number[][] | undefined;
    constructor(reply: Uint8Array, owned: boolean) {
        this.bytes = owned ? reply : new Uint8Array(reply);
        this.view = new DataView(this.bytes.buffer, this.bytes.byteOffset, this.bytes.byteLength);
        if (this.word(4) !== 1 || this.word(36) !== 28)
            throw new Error("Unsupported BAM table packet version or stride");
        this.frameTable = new DataView(this.bytes.buffer, this.bytes.byteOffset + 44, this.word(12) * 28);
    }
    private word(at: number): number {
        return this.view.getUint32(at, true);
    }
    get handle(): number {
        return this.word(8);
    }
    get transparentIndex(): number {
        return this.word(20);
    }
    get compressed(): boolean {
        return this.word(24) !== 0;
    }
    get paletteRevision(): number {
        return this.word(28);
    }
    get frameEntryOffset(): number {
        return this.word(40);
    }
    get frames(): ImageMetadata["frames"] {
        return (this.projectedFrames ??= Array.from({ length: this.word(12) }, (_, i) => {
            const at = 44 + i * 28;
            return {
                width: this.word(at),
                height: this.word(at + 4),
                offsetX: this.view.getInt32(at + 8, true),
                offsetY: this.view.getInt32(at + 12, true),
                readable: this.word(at + 16) !== 0,
                start: this.word(at + 20),
                rleEncoded: this.word(at + 24) !== 0,
            };
        }));
    }
    get sequences(): number[][] {
        if (!this.projectedSequences) {
            const count = this.word(16);
            const at = 44 + this.word(12) * 28;
            let cursor = at + count * 4;
            const sequences: number[][] = [];
            for (let i = 0; i < count; i++) {
                const refs: number[] = [];
                const length = this.word(at + i * 4);
                for (let j = 0; j < length; j++, cursor += 4) refs.push(this.word(cursor));
                sequences.push(refs);
            }
            this.projectedSequences = sequences;
        }
        return this.projectedSequences;
    }
    get diagnostics(): ImageMetadata["diagnostics"] {
        const length = this.word(32);
        return length ? parseJson<ImageMetadata["diagnostics"]>(this.bytes.subarray(this.bytes.length - length)) : [];
    }
}

function mapOutcome<T, U>(outcome: Outcome<T>, map: (value: T) => U): Outcome<U> {
    return outcome.ok ? { ok: true, value: map(outcome.value) } : outcome;
}

/** The value of a call the caller receives no outcome for; a refusal throws with the core's messages. */
function unwrap<T>(outcome: Outcome<T>): T {
    if (outcome.ok) return outcome.value;
    throw new CoreError(Status.Refused, outcome.diagnostics.map((d) => d.message).join("; "));
}

/** Wraps an export table that a host instantiated itself. */
export function createCore(exports: CoreExports): Core {
    let generation = 0;
    let reading = false;
    function synchronous<T>(read: () => T): T {
        const previous = reading;
        reading = true;
        try {
            const value = read();
            if (value !== null && (typeof value === "object" || typeof value === "function") && "then" in value)
                throw new Error("A core byte reader must be synchronous");
            return value;
        } finally {
            reading = previous;
        }
    }
    function scoped<T>(out: Uint8Array, read: (bytes: Uint8Array) => T): T {
        if (reading) throw new Error("A core byte read is already active");
        const buffer = exports.memory.buffer;
        const value = synchronous(() => read(out));
        if (exports.memory.buffer !== buffer) throw new Error("The core byte lease has expired");
        return value;
    }
    const ownBytes = (out: Uint8Array): Uint8Array => new Uint8Array(out);
    function lease(out: Uint8Array): CoreLease {
        const issued = generation;
        const buffer = exports.memory.buffer;
        const check = (): Uint8Array => {
            if (issued !== generation || exports.memory.buffer !== buffer)
                throw new Error("The core byte lease has expired");
            return out;
        };
        return {
            get bytes() {
                return check();
            },
            copy: () => new Uint8Array(check()),
            read: (read) => scoped(check(), read),
        };
    }
    /**
     * Fills input blocks and calls with their addresses and lengths. Consuming calls retain the input blocks;
     * other calls free them. Decode output synchronously, lease it, or copy once for retained bytes.
     */
    function call(
        inputs: readonly (Uint8Array | string | CoreSource)[],
        run: (...args: number[]) => Status,
    ): Outcome<Uint8Array>;
    function call<T>(
        inputs: readonly (Uint8Array | string | CoreSource)[],
        run: (...args: number[]) => Status,
        read: (out: Uint8Array) => T,
        consumeInput?: boolean | number,
    ): Outcome<T>;
    function call<T>(
        inputs: readonly (Uint8Array | string | CoreSource)[],
        run: (...args: number[]) => Status,
        read?: (out: Uint8Array) => T,
        consumeInput: boolean | number = false,
    ): Outcome<Uint8Array | T> {
        if (reading) throw new Error("Cannot call the core during an input or lease read");
        generation++;
        const blocks: [number, number, number][] = [];
        try {
            for (const input of inputs) {
                // UTF-8 needs at most three bytes per UTF-16 unit, including replacement of lone surrogates.
                const capacity = typeof input === "string" ? input.length * 3 : input.byteLength;
                if (!Number.isSafeInteger(capacity) || capacity < 0 || capacity > 0xffffffff)
                    throw new Error("Invalid core input byte length");
                const at = exports.alloc(capacity);
                if (at === 0 && capacity > 0) {
                    throw new Error(`the core could not allocate ${capacity} bytes for an input`);
                }
                // A fresh view per input: an earlier alloc may have grown memory and detached the previous one.
                const view = new Uint8Array(exports.memory.buffer, at, capacity);
                const block: [number, number, number] = [at, capacity, capacity];
                blocks.push(block);
                if (typeof input === "string") block[2] = encoder.encodeInto(input, view).written;
                else if (input instanceof Uint8Array) view.set(input);
                else {
                    synchronous(() => input.readInto(view));
                    if (view.buffer !== exports.memory.buffer)
                        throw new Error("Core input memory changed during the read");
                }
            }
        } catch (error) {
            for (const [at, length] of blocks) exports.dealloc(at, length);
            throw error;
        }
        // No finally around the call: an export that throws has trapped, and the instance is lost with its heap.
        const status = run(...blocks.flatMap(([at, , length]) => [at, length]));
        // Consuming image calls take their leading allocations even on refusal; other inputs remain borrowed.
        for (const [i, [at, length]] of blocks.entries()) {
            if (i >= (consumeInput === true ? 1 : consumeInput || 0)) exports.dealloc(at, length);
        }
        const out = new Uint8Array(exports.memory.buffer, exports.out_ptr(), exports.out_len());
        switch (status) {
            case Status.Ok:
                // JSON is consumed synchronously; byte results must outlive the module's next call.
                return { ok: true, value: read ? read(out) : new Uint8Array(out) };
            case Status.Refused:
                return { ok: false, diagnostics: parseJson<Diagnostic[]>(out) };
            case Status.BadHandle:
            case Status.BadInput:
                throw new CoreError(status, decoder.decode(out));
            default:
                throw new Error(`the core returned status ${String(status)}, which the boundary does not declare`);
        }
    }

    const callJson = <T>(inputs: readonly (Uint8Array | string)[], run: (...args: number[]) => Status): Outcome<T> =>
        call(inputs, run, parseJson<T>);
    const nothing = (): undefined => undefined;
    function frameRead<T>(
        handle: number,
        indices: readonly number[],
        read: (out: Uint8Array) => T,
        knownRevision = 0,
    ): T {
        const source: CoreSource = {
            byteLength: indices.length * 4,
            readInto: (bytes) => {
                const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
                indices.forEach((index, i) => view.setUint32(i * 4, index, true));
            },
        };
        return unwrap(call([source], (p, n) => exports.image_frames(handle, p, n, knownRevision), read));
    }
    function bamRead<T>(
        bytes: Uint8Array | CoreSource,
        inner: Uint8Array | CoreSource | undefined,
        read: (out: Uint8Array) => T,
    ): T {
        return unwrap(
            call([bytes, inner ?? new Uint8Array()], (p, n, q, m) => exports.image_bam_read(p, n, q, m), read, 2),
        );
    }
    // TLK lookups share the once-per-instance initialization used by the binary document paths.
    unwrap(call([], () => exports.tlk_warm()));

    function document(opened: Opened): CoreDoc {
        const { handle } = opened;
        let freed = false;
        return {
            handle,
            openDiagnostics: opened.diagnostics,
            openLayout: opened.layout,
            layout: () => unwrap(callJson<Layout>([], () => exports.doc_layout(handle))),
            bytes: () => unwrap(call([], () => exports.doc_bytes(handle))),
            get: (section, index, name) =>
                unwrap(
                    callJson<Value>([encoder.encode(name)], (p, n) => exports.doc_get(handle, section, index, p, n)),
                ),
            set: (section, index, name, value) =>
                mapOutcome(
                    call([encoder.encode(name), encoder.encode(JSON.stringify(value))], (p, n, v, m) =>
                        exports.doc_set(handle, section, index, p, n, v, m),
                    ),
                    nothing,
                ),
            op: (op) =>
                callJson<OpResult>([encoder.encode(JSON.stringify(op))], (p, n) => exports.doc_op(handle, p, n)),
            validate: () => unwrap(callJson<Diagnostic[]>([], () => exports.doc_validate(handle))),
            write: () => call([], () => exports.doc_write(handle)),
            replaceBytes: (bytes) => callJson<DocState>([bytes], (p, n) => exports.doc_replace_bytes(handle, p, n)),
            group: (body) => {
                unwrap(call([], () => exports.doc_group_begin(handle)));
                try {
                    return body();
                } finally {
                    unwrap(call([], () => exports.doc_group_end(handle)));
                }
            },
            undo: () => callJson<DocState>([], () => exports.doc_undo(handle)),
            redo: () => callJson<DocState>([], () => exports.doc_redo(handle)),
            journal: () => unwrap(callJson<Journal>([], () => exports.doc_journal(handle))),
            markSaved: () => {
                unwrap(call([], () => exports.doc_mark_saved(handle)));
            },
            free: () => {
                if (freed) return;
                unwrap(call([], () => exports.doc_free(handle)));
                freed = true;
            },
        };
    }

    return {
        info: () => unwrap(callJson<CoreInfo>([], () => exports.core_info())),
        imageOpenInflated: (bytes, inner) =>
            call([bytes, inner], (p, n, q, m) => exports.image_open_inflated(p, n, q, m), imageMetadata, 2),
        imageDefaultPalette: () => unwrap(call([], () => exports.image_default_palette())),
        imageBamReadLease: (bytes, inner) => bamRead(bytes, inner, lease),
        imageBamRead: (bytes, inner) => {
            const packet = bamRead(bytes, inner, ownBytes);
            const view = new DataView(packet.buffer);
            const metadataAt = view.getUint32(packet.length - 4, true);
            const sourceAt = view.getUint32(metadataAt - 8, true);
            const sourceLength = view.getUint32(metadataAt - 4, true);
            return {
                packet,
                source: packet.subarray(sourceAt, sourceAt + sourceLength),
                metadata: bamMetadata(packet.subarray(metadataAt, -4), true),
            };
        },
        imageFrmSource: (bytes) =>
            unwrap(
                call(
                    [bytes],
                    (p, n) => exports.image_open_owned(p, n, 6),
                    (out) => new DataView(out.buffer, out.byteOffset, out.byteLength).getUint32(0, true),
                    true,
                ),
            ),
        imageCombine: (handles) => {
            const bytes = new Uint8Array(handles.length * 4);
            const view = new DataView(bytes.buffer);
            handles.forEach((handle, i) => view.setUint32(i * 4, handle ?? 0, true));
            return unwrap(call([bytes], (p, n) => exports.image_combine(p, n), imageMetadata));
        },
        imageOpen: (bytes, format, inflate) => {
            if (format === "bam" && inflate) {
                let inner: Uint8Array | undefined;
                const source: CoreSource = {
                    byteLength: bytes.byteLength,
                    readInto(target) {
                        if (bytes instanceof Uint8Array) target.set(bytes);
                        else synchronous(() => bytes.readInto(target));
                        inner = synchronous(() => inflate(target));
                    },
                };
                const inflated: CoreSource = {
                    get byteLength() {
                        return inner?.byteLength ?? 0;
                    },
                    readInto(target) {
                        if (inner) target.set(inner);
                    },
                };
                return call(
                    [source, inflated],
                    (p, n, q, m) => {
                        if (inner) return exports.image_open_inflated(p, n, q, m);
                        exports.dealloc(q, m);
                        return exports.image_open_owned(p, n, 7);
                    },
                    imageMetadata,
                    2,
                );
            }
            return call(
                [bytes],
                (p, n) =>
                    exports.image_open_owned(
                        p,
                        n,
                        { frm: 1, pal: 2, png: 3, directory: 4, "fallout-palette": 5, bam: 7, bmp: 8 }[format],
                    ),
                imageMetadata,
                true,
            );
        },
        imageCreate: (bytes, options) =>
            unwrap(
                callJson<ImageMetadata>([bytes, JSON.stringify(options)], (p, n, o, m) =>
                    exports.image_create(p, n, o, m),
                ),
            ),
        imageFrames: (handle, indices, knownRevision) => frameRead(handle, indices, ownBytes, knownRevision),
        imageFramesLease: (handle, indices, knownRevision) => frameRead(handle, indices, lease, knownRevision),
        withImageSourceFrames: (handle, read) =>
            unwrap(
                call(
                    [],
                    () => exports.image_source_frames(handle),
                    (out) => scoped(out, read),
                ),
            ),
        withImageFrames: (handle, indices, read, knownRevision) =>
            frameRead(handle, indices, (out) => scoped(out, read), knownRevision),
        imageCall: <T>(handle: number, operation: ImageOperation): T =>
            unwrap(callJson<T>([JSON.stringify(operation)], (p, n) => exports.image_call(handle, p, n))),
        imageData: (handle, operation) =>
            unwrap(call([JSON.stringify(operation)], (p, n) => exports.image_call(handle, p, n))),
        imageBytes: (handle) =>
            unwrap(call([JSON.stringify({ op: "bytes" })], (p, n) => exports.image_call(handle, p, n))),
        imageFree: (handle) => {
            unwrap(call([], () => exports.image_free(handle)));
        },
        imageEncode: (bytes, options) =>
            unwrap(call([bytes, JSON.stringify(options)], (p, n, o, m) => exports.image_encode(p, n, o, m))),
        animationCall: <T>(bytes: Uint8Array, options: AnimationOperation): T =>
            unwrap(callJson<T>([bytes, JSON.stringify(options)], (p, n, o, m) => exports.animation_call(p, n, o, m))),
        animationBytes: (bytes, options) =>
            unwrap(call([bytes, JSON.stringify(options)], (p, n, o, m) => exports.animation_call(p, n, o, m))),
        tlkLayout: { headerBytes: exports.tlk_header_size(), entryBytes: exports.tlk_entry_size() },
        openTlk: (bytes, fileSize) =>
            mapOutcome(
                call(
                    [bytes],
                    (p, n) => exports.tlk_open(p, n, fileSize ?? n),
                    (packet): TlkOpened => {
                        const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                        return {
                            handle: view.getUint32(0, true),
                            count: view.getUint32(4, true),
                            languageId: view.getUint16(8, true),
                        };
                    },
                ),
                (opened): CoreTlk => {
                    const request = (operation: object): Outcome<Uint8Array> =>
                        call([JSON.stringify(operation)], (p, n) => exports.tlk_call(opened.handle, p, n));
                    const query = <T>(operation: object): T =>
                        unwrap(
                            callJson<T>([JSON.stringify(operation)], (p, n) => exports.tlk_call(opened.handle, p, n)),
                        );
                    let freed = false;
                    let count = opened.count;
                    return {
                        get count() {
                            return count;
                        },
                        languageId: opened.languageId,
                        get openDiagnostics() {
                            return query<Diagnostic[]>({ op: "validate" });
                        },
                        get: (index) => query<TlkRead>({ op: "get", index }),
                        entry: (index) => query<TlkEntry | null>({ op: "entry", index }),
                        range: (index, entry) =>
                            unwrap(
                                call(
                                    [entry ?? new Uint8Array()],
                                    (p, n) => exports.tlk_range(opened.handle, index, p, n),
                                    (packet): TlkRangeRead => {
                                        const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                                        const state = view.getUint16(2, true);
                                        return {
                                            flags: view.getUint16(0, true),
                                            range:
                                                state === 1 ? [view.getUint32(4, true), view.getUint32(8, true)] : null,
                                            diagnostics:
                                                state === 2 ? parseJson<Diagnostic[]>(packet.subarray(12)) : [],
                                        };
                                    },
                                ),
                            ),
                        load: (input, size = input.length) =>
                            unwrap(
                                callJson<Diagnostic[]>([input], (p, n) => exports.tlk_load(opened.handle, p, n, size)),
                            ),
                        rows: (start, rowCount) => {
                            const packet = unwrap(call([], () => exports.tlk_rows(opened.handle, start, rowCount)));
                            const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                            const rows: TlkRow[] = [];
                            const length = view.getUint32(0, true);
                            let offset = 4;
                            for (let i = 0; i < length; i++) {
                                const flags = view.getUint16(offset, true);
                                const present = view.getUint16(offset + 2, true) !== 0;
                                const size = view.getUint32(offset + 4, true);
                                offset += 8;
                                rows.push({ flags, bytes: present ? packet.subarray(offset, offset + size) : null });
                                offset += size;
                            }
                            return rows;
                        },
                        validate: () => query<Diagnostic[]>({ op: "validate" }),
                        bytes: () => unwrap(request({ op: "bytes" })),
                        encode: () => request({ op: "encode" }),
                        append: (input) => {
                            const index = query<number>({ op: "append", bytes: [...input] });
                            count = Math.max(count, index + 1);
                            return index;
                        },
                        free: () => {
                            if (!freed) {
                                unwrap(request({ op: "free" }));
                                freed = true;
                            }
                        },
                    };
                },
            ),
        textRead: <O extends TextReadOptions>(input: Uint8Array | string, options: O) => {
            if (options.format === "tra" && options.profile === "index") {
                // Exact-size input avoids retaining a three-times-UTF-16 reservation for large ASCII files.
                const inputBytes = typeof input === "string" ? encoder.encode(input) : input;
                const packet = unwrap(
                    call([inputBytes, encoder.encode(JSON.stringify(options))], (b, n, o, m) =>
                        exports.text_read(b, n, o, m),
                    ),
                );
                const bytes = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                const unclosed = bytes.getUint32(4, true);
                const packedIndex = new Uint32Array(packet.buffer, packet.byteOffset, packet.byteLength / 4);
                if (new Uint8Array(new Uint32Array([1]).buffer)[0] !== 1) {
                    for (let i = 0; i < packedIndex.length; i++) packedIndex[i] = bytes.getUint32(i * 4, true);
                }
                const result: TraReadResult = {
                    format: "tra",
                    specVersion: 1,
                    entries: [],
                    packedIndex,
                    unclosedAt: unclosed === 0xffffffff ? null : unclosed,
                    diagnostics: [],
                };
                // The closed TRA/index option above selects this packet and its corresponding result type.
                return result as TextReadResult<O>;
            }
            return unwrap(
                callJson<TextReadResult<O>>(
                    [
                        input,
                        encoder.encode(
                            JSON.stringify(
                                typeof input === "string"
                                    ? { ...options, hasLoneSurrogate: !input.isWellFormed() }
                                    : options,
                            ),
                        ),
                    ],
                    (b, n, o, m) => exports.text_read(b, n, o, m),
                ),
            );
        },
        textFormat: <O extends { readonly format: "tra" | "2da"; readonly profile: "editor" }>(
            text: string,
            options: O,
        ): O extends { readonly format: "tra" } ? TraWritePlan : TextFormatResult => {
            const result = unwrap(
                callJson<O extends { readonly format: "tra" } ? TraWritePlan : TextFormatResult>(
                    [text, encoder.encode(JSON.stringify({ ...options, hasLoneSurrogate: !text.isWellFormed() }))],
                    (b, n, o, m) => exports.text_format(b, n, o, m),
                ),
            );
            return result.warning && options.format === "2da" ? { ...result, text } : result;
        },
        textEdit: (text, options) =>
            unwrap(
                callJson<TraWritePlan>(
                    [
                        text,
                        encoder.encode(
                            JSON.stringify({
                                ...options,
                                messages: options.messages.map(([key, value]) => [
                                    key.toWellFormed(),
                                    value.toWellFormed(),
                                ]),
                            }),
                        ),
                    ],
                    (b, n, o, m) => exports.text_edit(b, n, o, m),
                ),
            ),
        create: (format, records = []) =>
            mapOutcome(
                callJson<Opened>([encoder.encode(format), encoder.encode(JSON.stringify(records))], (f, n, r, m) =>
                    exports.doc_create(f, n, r, m),
                ),
                document,
            ),
        open: (bytes, format) =>
            mapOutcome(
                callJson<Opened>([bytes, encoder.encode(format)], (b, n, f, m) => exports.doc_open(b, n, f, m)),
                document,
            ),
    };
}
