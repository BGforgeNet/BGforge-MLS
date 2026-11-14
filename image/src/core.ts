/** Typed image projections over Rust byte packets with explicit ownership. */
import { defaultCore, type CoreSource, type ImageMetadata, type ImageEncode } from "@bgforge/binary/core";
import {
    type Animation,
    type Frame,
    type IndexedAnimation,
    type Rgba,
    FRM_FACINGS,
    emptyPalette,
    isRgbaAnimation,
} from "./model/animation.ts";

export function openImage(
    bytes: Uint8Array | CoreSource,
    format: "frm" | "pal" | "png" | "directory" | "fallout-palette",
): ImageMetadata {
    const opened = defaultCore().imageOpen(bytes, format);
    if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
    return opened.value;
}
export function packetPalette(packet: Uint8Array): Rgba[] | undefined {
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    const count = view.getUint32(8, true);
    const size = view.getUint32(20, true);
    if (!size) return undefined;
    const start = 32 + count * 40;
    const palette: Rgba[] = [];
    for (let i = 0; i < 256; i++)
        palette.push({
            r: view.getUint8(start + i * 4),
            g: view.getUint8(start + i * 4 + 1),
            b: view.getUint8(start + i * 4 + 2),
            a: view.getUint8(start + i * 4 + 3),
        });
    return palette;
}
export function packetFrames(packet: Uint8Array, allowUnreadable = false): Frame[] {
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    const frames: Frame[] = [];
    const count = view.getUint32(8, true);
    for (let i = 0; i < count; i++) {
        const at = 32 + i * 40;
        if (!allowUnreadable && view.getUint32(at + 28, true) === 0)
            throw new Error(`Frame ${view.getUint32(at, true)} is unreadable`);
        const offset = view.getUint32(at + 32, true);
        const length = view.getUint32(at + 36, true);
        const pixels = packet.subarray(offset, offset + length);
        frames.push({
            width: view.getUint32(at + 4, true),
            height: view.getUint32(at + 8, true),
            offsetX: view.getInt32(at + 12, true),
            offsetY: view.getInt32(at + 16, true),
            pixels,
            rawEncoding: pixels,
        });
    }
    return frames;
}
export function animationFromHandle(meta: ImageMetadata): IndexedAnimation {
    const packet = defaultCore().imageFrames(
        meta.handle,
        meta.frames.map((_, i) => i),
    );
    return {
        frames: packetFrames(packet),
        palette: packetPalette(packet) ?? emptyPalette(),
        sequences: meta.sequences.map((refs, i) => ({ frameRefs: [...refs], facing: FRM_FACINGS[i] ?? "none" })),
        meta: {
            sourceFormat: "frm",
            frmVersion: 4,
            directionLayout: "frm6",
            fps: meta.fps ?? 0,
            actionFrame: meta.actionFrame ?? 0,
            dirOffsetsX: [...(meta.directionX ?? [0, 0, 0, 0, 0, 0])],
            dirOffsetsY: [...(meta.directionY ?? [0, 0, 0, 0, 0, 0])],
        },
    };
}
export function readFrmCore(bytes: Uint8Array): IndexedAnimation {
    const meta = openImage(bytes, "frm");
    try {
        if (meta.diagnostics.some((d) => d.code === "truncated-header" || d.code === "truncated-frame-header"))
            throw new Error(meta.diagnostics.map((d) => d.message).join("; "));
        const animation = animationFromHandle(meta);
        sources.set(animation, {
            bytes: new Uint8Array(bytes),
            shape: shape(animation),
            spans: meta.frames.map((f) => [f.start ?? 0, f.length ?? 0]),
        });
        return animation;
    } finally {
        defaultCore().imageFree(meta.handle);
    }
}
/** Instantiates the shared core and its warm image paths, so a later first open does not pay for them. */
export function warmImageCore(): void {
    defaultCore();
}
export function readPalCore(bytes: Uint8Array): Rgba[] {
    const meta = openImage(bytes, "pal");
    try {
        const palette = defaultCore().withImageFrames(meta.handle, [], packetPalette);
        if (!palette) throw new Error("parsePal: .pal truncated (need 768 bytes for 256 RGB entries)");
        return palette;
    } finally {
        defaultCore().imageFree(meta.handle);
    }
}
export function modelInput(
    anim: Animation,
    format: ImageEncode["format"],
): { bytes: Uint8Array; options: ImageEncode } {
    prepareFrmPixels(anim);
    const indexed = !isRgbaAnimation(anim);
    const palette = indexed ? anim.palette : undefined;
    const paletteBytes = palette ? 1024 : 0;
    const size = anim.frames.reduce((n, f) => n + f.pixels.length, paletteBytes);
    const bytes = new Uint8Array(size);
    if (palette) palette.forEach((c, i) => bytes.set([c.r, c.g, c.b, c.a], i * 4));
    let start = paletteBytes;
    const frames = anim.frames.map((f) => {
        const result = {
            width: f.width,
            height: f.height,
            offsetX: f.offsetX,
            offsetY: f.offsetY,
            start,
            length: f.pixels.length,
        };
        bytes.set(f.pixels, start);
        start += f.pixels.length;
        return result;
    });
    return {
        bytes,
        options: {
            format,
            model: indexed ? "indexed" : "rgba",
            palette: palette ? 0 : null,
            frames,
            sequences: anim.sequences.map((s) => s.frameRefs),
            fps: anim.meta.fps ?? 0,
            actionFrame: anim.meta.actionFrame ?? 0,
            directionX: anim.meta.dirOffsetsX ?? [0, 0, 0, 0, 0, 0],
            directionY: anim.meta.dirOffsetsY ?? [0, 0, 0, 0, 0, 0],
        },
    };
}

export function encodeCore(anim: Animation, format: ImageEncode["format"], manifest?: unknown): Uint8Array {
    const input = modelInput(anim, format);
    return defaultCore().imageEncode(input.bytes, {
        ...input.options,
        ...(manifest === undefined ? {} : { manifest }),
    });
}
interface Source {
    bytes: Uint8Array;
    shape: string;
    spans: [number, number][];
}
const sources = new WeakMap<IndexedAnimation, Source>();
function shape(anim: IndexedAnimation): string {
    return JSON.stringify({
        meta: [
            anim.meta.fps ?? 0,
            anim.meta.actionFrame ?? 0,
            anim.meta.frmVersion ?? 4,
            anim.meta.dirOffsetsX ?? [0, 0, 0, 0, 0, 0],
            anim.meta.dirOffsetsY ?? [0, 0, 0, 0, 0, 0],
        ],
        sequences: anim.sequences.map((s) => s.frameRefs),
        frames: anim.frames.map((f) => [f.width, f.height, f.offsetX, f.offsetY]),
    });
}
export function writeFrmCore(anim: IndexedAnimation): Uint8Array {
    prepareFrmPixels(anim);
    const source = sources.get(anim);
    if (
        source &&
        source.shape === shape(anim) &&
        anim.frames.every((f, i) => {
            const span = source.spans[i];
            return span && f.pixels.length === span[1] && f.pixels.every((p, j) => p === source.bytes[span[0] + j]);
        })
    )
        return new Uint8Array(source.bytes);
    return encodeCore(anim, "frm");
}
export function writePalCore(palette: Rgba[], original?: Uint8Array): Uint8Array {
    if (palette.length !== 256) throw new Error("PAL requires exactly 256 colours");
    const bytes = new Uint8Array(1024 + (original?.length ?? 0));
    palette.forEach((c, i) => bytes.set([c.r, c.g, c.b, c.a], i * 4));
    if (original) bytes.set(original, 1024);
    return defaultCore().imageEncode(bytes, {
        format: "pal",
        model: "indexed",
        palette: 0,
        frames: [],
        ...(original ? { original: 1024 } : {}),
    });
}
export function combineFrmCore(files: readonly (Uint8Array | undefined)[]): IndexedAnimation {
    const animation = combineFrmLazy(files);
    try {
        prepareFrmPixels(animation);
        return animation;
    } finally {
        freeFrmPixels(animation);
    }
}
/** Combines source tables; the document releases the retained member bytes on disposal. */
export function combineFrmLazy(files: readonly (Uint8Array | undefined)[]): IndexedAnimation {
    const parts: (number | undefined)[] = [];
    let combined: ImageMetadata | undefined;
    try {
        for (let i = 0; i < 6; i++) {
            const bytes = files[i];
            parts.push(bytes ? defaultCore().imageFrmSource(bytes) : undefined);
        }
        combined = defaultCore().imageCombine(parts.map((p) => p ?? null));
        const animation = lazyFrmAnimation(combined);
        combined = undefined;
        return animation;
    } finally {
        if (combined) defaultCore().imageFree(combined.handle);
        parts.forEach((p) => {
            if (p) defaultCore().imageFree(p);
        });
    }
}
export function splitFrmCore(anim: IndexedAnimation): IndexedAnimation[] {
    const input = modelInput(anim, "frm");
    const doc = defaultCore().imageCreate(input.bytes, input.options);
    let parts: ImageMetadata[] = [];
    try {
        parts = defaultCore().imageCall<ImageMetadata[]>(doc.handle, { op: "split" });
        return parts.map((part) => animationFromHandle(part));
    } finally {
        parts.forEach((p) => defaultCore().imageFree(p.handle));
        defaultCore().imageFree(doc.handle);
    }
}
export function firstFrmFrame(bytes: Uint8Array): Frame {
    const doc = openImage(bytes, "frm");
    try {
        const frame = packetFrames(defaultCore().imageFrames(doc.handle, [0]))[0];
        if (!frame) throw new Error("FRM has no frames");
        return frame;
    } finally {
        defaultCore().imageFree(doc.handle);
    }
}

/** Read the first frame synchronously. Copy only values that must survive the reader; do not call the core. */
export function withFirstImageFrame<T>(bytes: Uint8Array, format: "frm" | "bmp", read: (frame: Frame) => T): T {
    const opened = defaultCore().imageOpen(bytes, format);
    if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
    const doc = opened.value;
    try {
        return defaultCore().withImageFrames(doc.handle, [0], (packet) => {
            const frame = packetFrames(packet)[0];
            if (!frame) throw new Error("Image has no frames");
            return read(frame);
        });
    } finally {
        defaultCore().imageFree(doc.handle);
    }
}

export function indexedPngCore(
    width: number,
    height: number,
    pixels: Uint8Array,
    palette: Rgba[],
    transparentIndex: number,
): Uint8Array {
    return encodeCore(
        {
            frames: [{ width, height, pixels, offsetX: 0, offsetY: 0 }],
            sequences: [],
            palette: palette.map((c, i) => ({ ...c, a: i === transparentIndex ? 0 : 255 })),
            meta: { sourceFormat: "frm" },
        },
        "png",
    );
}
export function apngCore(
    frames: readonly { width: number; height: number; pixels: Uint8Array }[],
    palette: Rgba[] | undefined,
    transparentIndex: number,
    fps: number,
): Uint8Array {
    const model = frames.map((f) => ({ ...f, offsetX: 0, offsetY: 0 }));
    return encodeCore(
        palette
            ? {
                  frames: model,
                  sequences: [],
                  palette: palette.map((c, i) => ({ ...c, a: i === transparentIndex ? 0 : 255 })),
                  meta: { sourceFormat: "frm", fps },
              }
            : { colorModel: "rgba", frames: model, sequences: [], meta: { sourceFormat: "bamv2", fps } },
        "apng",
    );
}

interface LazyFrm {
    metadata: ImageMetadata;
    cache: Map<number, Frame>;
    active: boolean;
    materialized: boolean;
    packet?: { bytes: Uint8Array; indices: number[] };
}
const lazyFrames = new WeakMap<Animation, LazyFrm>();
const pendingFrames = new WeakMap<Frame, { animation: Animation; index: number; state: LazyFrm }>();
class LazyFrmFrame implements Frame {
    width: number;
    height: number;
    offsetX: number;
    offsetY: number;
    constructor(width: number, height: number, offsetX: number, offsetY: number) {
        this.width = width;
        this.height = height;
        this.offsetX = offsetX;
        this.offsetY = offsetY;
    }
    get pixels(): Uint8Array {
        const pending = pendingFrames.get(this);
        if (!pending) throw new Error("Frame source is unavailable");
        prepareFrmPixels(pending.animation, new Set([pending.index]));
        return pending.state.cache.get(pending.index)?.pixels ?? new Uint8Array();
    }
}
/** Opens frame tables only; explicit batches fill the owned pixel cache. */
export function openFrmLazy(bytes: Uint8Array | CoreSource): IndexedAnimation {
    const metadata = openImage(bytes, "frm");
    const animation = lazyFrmAnimation(metadata);
    sources.set(animation, {
        get bytes() {
            const owned = defaultCore().imageBytes(metadata.handle);
            Object.defineProperty(this, "bytes", { value: owned });
            return owned;
        },
        get shape() {
            const value = JSON.stringify({
                meta: [
                    metadata.fps ?? 0,
                    metadata.actionFrame ?? 0,
                    4,
                    metadata.directionX ?? [0, 0, 0, 0, 0, 0],
                    metadata.directionY ?? [0, 0, 0, 0, 0, 0],
                ],
                sequences: metadata.sequences,
                frames: metadata.frames.map((f) => [f.width, f.height, f.offsetX, f.offsetY]),
            });
            Object.defineProperty(this, "shape", { value });
            return value;
        },
        get spans(): [number, number][] {
            const value: [number, number][] = metadata.frames.map((f) => [f.start ?? 0, f.length ?? 0]);
            Object.defineProperty(this, "spans", { value });
            return value;
        },
    });
    return animation;
}
function lazyFrmAnimation(metadata: ImageMetadata): IndexedAnimation {
    const state: LazyFrm = {
        metadata,
        active: true,
        materialized: false,
        get cache() {
            const value = new Map<number, Frame>();
            Object.defineProperty(this, "cache", { value });
            return value;
        },
    };
    const animation: IndexedAnimation = {
        get palette() {
            const value = emptyPalette();
            Object.defineProperty(this, "palette", { value, writable: true, configurable: true, enumerable: true });
            return value;
        },
        get frames() {
            const frames = metadata.frames.map((f, index) => {
                const frame = new LazyFrmFrame(f.width, f.height, f.offsetX, f.offsetY);
                pendingFrames.set(frame, { animation, index, state });
                return frame;
            });
            Object.defineProperty(animation, "frames", {
                value: frames,
                writable: true,
                configurable: true,
                enumerable: true,
            });
            state.materialized = true;
            const packet = state.packet;
            if (packet) {
                installFrmPixels(animation, state, packet.indices, packet.bytes);
                delete state.packet;
            }
            return frames;
        },
        sequences: metadata.sequences.map((refs, i) => ({ frameRefs: [...refs], facing: FRM_FACINGS[i] ?? "none" })),
        meta: {
            sourceFormat: "frm",
            frmVersion: 4,
            directionLayout: "frm6",
            fps: metadata.fps ?? 0,
            actionFrame: metadata.actionFrame ?? 0,
            dirOffsetsX: [...(metadata.directionX ?? [0, 0, 0, 0, 0, 0])],
            dirOffsetsY: [...(metadata.directionY ?? [0, 0, 0, 0, 0, 0])],
        },
    };
    lazyFrames.set(animation, state);
    return animation;
}

/** Builds wire geometry and spans without constructing editable frames. */
export function frmPacketView(
    animation: Animation,
    include?: ReadonlySet<number>,
):
    | {
          frames: {
              width: number;
              height: number;
              offsetX: number;
              offsetY: number;
              span?: { start: number; length: number };
          }[];
          pixels: ArrayBuffer;
      }
    | undefined {
    const state = lazyFrames.get(animation);
    const table = state?.metadata.frameTable;
    if (!state?.active || state.materialized || !table) return;
    const count = table.byteLength / 28;
    const indices = include
        ? [...include].filter((i) => Number.isInteger(i) && i >= 0 && i < count)
        : Array.from({ length: count }, (_, i) => i);
    const packet = defaultCore().imageFrames(state.metadata.handle, indices);
    state.packet = { bytes: packet, indices };
    const frames: {
        width: number;
        height: number;
        offsetX: number;
        offsetY: number;
        span?: { start: number; length: number };
    }[] = Array.from({ length: count }, (_, i) => {
        const at = i * 28;
        return {
            width: table.getUint32(at, true),
            height: table.getUint32(at + 4, true),
            offsetX: table.getInt32(at + 8, true),
            offsetY: table.getInt32(at + 12, true),
        };
    });
    const spans = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    indices.forEach((index, i) => {
        if (!spans.getUint32(32 + i * 40 + 28, true)) throw new Error(`Frame ${index} is unreadable`);
        frames[index]!.span = {
            start: packet.byteOffset + spans.getUint32(32 + i * 40 + 32, true),
            length: spans.getUint32(32 + i * 40 + 36, true),
        };
    });
    if (!(packet.buffer instanceof ArrayBuffer)) throw new Error("Expected an owned image buffer");
    return { frames, pixels: packet.buffer };
}

function installFrmPixels(animation: Animation, state: LazyFrm, indices: number[], packet: Uint8Array): void {
    const decoded = packetFrames(packet);
    indices.forEach((index, i) => {
        const frame = decoded[i];
        const target = animation.frames[index];
        if (frame && target) {
            state.cache.set(index, frame);
            Object.defineProperties(target, {
                pixels: { value: frame.pixels, writable: true, configurable: true, enumerable: true },
                rawEncoding: { value: frame.pixels, writable: true, configurable: true, enumerable: true },
            });
            pendingFrames.delete(target);
        }
    });
}
export function prepareFrmPixels(animation: Animation, include?: ReadonlySet<number>): Uint8Array | undefined {
    const state = lazyFrames.get(animation);
    if (!state || !state.active) return;
    // Access installs the retained packet before deciding which indices still need a core call.
    const frames = animation.frames;
    const indices = [...(include ?? frames.keys())].filter(
        (i) => Number.isInteger(i) && i >= 0 && i < frames.length && !state.cache.has(i),
    );
    let packet: Uint8Array | undefined;
    if (indices.length) {
        packet = defaultCore().imageFrames(state.metadata.handle, indices);
        installFrmPixels(animation, state, indices, packet);
    }
    if (state.cache.size === animation.frames.length) {
        // The source snapshot must survive the handle when all frames have been materialized.
        if (!isRgbaAnimation(animation)) void sources.get(animation)?.bytes;
        defaultCore().imageFree(state.metadata.handle);
        state.active = false;
    }
    return packet;
}
export function freeFrmPixels(animation: Animation): void {
    const state = lazyFrames.get(animation);
    if (state?.active) {
        defaultCore().imageFree(state.metadata.handle);
        state.active = false;
    }
}

/** Copies editable state while retaining immutable source bytes for exact unchanged saves. */
export function cloneImageAnimation(animation: Animation): Animation {
    prepareFrmPixels(animation);
    const copy = structuredClone(animation);
    if (!isRgbaAnimation(animation) && !isRgbaAnimation(copy)) {
        const source = sources.get(animation);
        if (source) sources.set(copy, source);
    }
    return copy;
}
