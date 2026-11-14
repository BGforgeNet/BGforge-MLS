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

import {
    bamAnimationFromMetadata,
    bamMetadata,
    bamPacketView,
    prepareBamPixels,
    freeBamPixels,
    cloneBamAnimation,
    retainedPixelLength,
    frameMatchesRetained,
    withBamFrames,
} from "./ie-lazy.ts";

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
        const palette = packetPalette(defaultCore().imageFrames(meta.handle, []));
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
    const indexed = !isRgbaAnimation(anim);
    const palette = indexed ? anim.palette : undefined;
    const paletteBytes = palette ? 1024 : 0;
    const deferred = anim.frames.some((frame) => retainedPixelLength(frame) !== undefined);
    const lengths = anim.frames.map((frame) =>
        deferred ? (retainedPixelLength(frame) ?? frame.pixels.length) : frame.pixels.length,
    );
    const size = lengths.reduce((n, length) => n + length, paletteBytes);
    const bytes = new Uint8Array(size);
    if (palette) palette.forEach((c, i) => bytes.set([c.r, c.g, c.b, c.a], i * 4));
    let start = paletteBytes;
    const frames = anim.frames.map((f, index) => {
        const result = {
            width: f.width,
            height: f.height,
            offsetX: f.offsetX,
            offsetY: f.offsetY,
            start,
            length: lengths[index]!,
        };
        if (!deferred) bytes.set(f.pixels, start);
        start += result.length;
        return result;
    });
    if (deferred)
        withBamFrames(anim, [...anim.frames.keys()], (decoded) => {
            for (const [index, frame] of decoded) {
                const span = frames[index]!;
                if (frame.pixels.length !== span.length) throw new Error("Image frame pixels do not match dimensions");
                bytes.set(frame.pixels, span.start);
            }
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
    const source = sources.get(anim);
    if (
        source &&
        source.shape === shape(anim) &&
        anim.frames.every((f, i) => {
            if (frameMatchesRetained(anim, i)) return true;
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
        const animation = bamAnimationFromMetadata(combined);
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

export function openFrmLazy(bytes: Uint8Array | CoreSource): IndexedAnimation {
    const metadata = openImage(bytes, "frm");
    const animation = bamAnimationFromMetadata(metadata);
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
/** Display packets are owned by the message, never retained on editable frames. */
export function frmPacketView(animation: Animation, include?: ReadonlySet<number>): ReturnType<typeof bamPacketView> {
    const metadata = bamMetadata(animation);
    if (animation.meta.sourceFormat !== "frm" || metadata?.format !== "frm") return;
    if (Object.getOwnPropertyDescriptor(animation, "frames")?.value) return bamPacketView(animation, include);
    const table = metadata.frameTable;
    const frames = table
        ? Array.from({ length: table.byteLength / 28 }, (_, i) => ({
              width: table.getUint32(i * 28, true),
              height: table.getUint32(i * 28 + 4, true),
              offsetX: table.getInt32(i * 28 + 8, true),
              offsetY: table.getInt32(i * 28 + 12, true),
              span: undefined as { start: number; length: number } | undefined,
          }))
        : metadata.frames.map((f) => ({
              width: f.width,
              height: f.height,
              offsetX: f.offsetX,
              offsetY: f.offsetY,
              span: undefined as { start: number; length: number } | undefined,
          }));
    const indices = [...(include ?? frames.keys())].filter((i) => Number.isInteger(i) && i >= 0 && i < frames.length);
    return defaultCore().withImageFrames(metadata.handle, indices, (packet) => {
        const owned = new Uint8Array(packet);
        const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
        indices.forEach((index, i) => {
            frames[index]!.span = {
                start: view.getUint32(32 + i * 40 + 32, true),
                length: view.getUint32(32 + i * 40 + 36, true),
            };
        });
        return { frames, pixels: owned.buffer };
    });
}
export function prepareFrmPixels(animation: Animation, include?: ReadonlySet<number>): undefined {
    if (bamMetadata(animation)?.format === "frm") prepareBamPixels(animation, include);
}
export function freeFrmPixels(animation: Animation): void {
    if (bamMetadata(animation)?.format === "frm") freeBamPixels(animation);
}
/** Share immutable frame sources and copy only editable state. */
export function cloneImageAnimation(animation: Animation): Animation {
    const copy = cloneBamAnimation(animation) ?? structuredClone(animation);
    if (!isRgbaAnimation(animation) && !isRgbaAnimation(copy)) {
        const source = sources.get(animation);
        if (source) sources.set(copy, source);
    }
    return copy;
}
