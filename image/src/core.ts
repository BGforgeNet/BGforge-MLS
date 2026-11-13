/** Typed image projections over the owned Rust byte boundary. */
import { defaultCore, type ImageMetadata, type ImageEncode } from "@bgforge/binary/core";
import {
    type Animation,
    type Frame,
    type IndexedAnimation,
    type Rgba,
    FRM_FACINGS,
    emptyPalette,
    isRgbaAnimation,
} from "./model/animation.ts";

export function openImage(bytes: Uint8Array, format: "frm" | "pal" | "png"): ImageMetadata {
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
    return Array.from({ length: 256 }, (_, i) => ({
        r: view.getUint8(start + i * 4),
        g: view.getUint8(start + i * 4 + 1),
        b: view.getUint8(start + i * 4 + 2),
        a: view.getUint8(start + i * 4 + 3),
    }));
}
export function packetFrames(packet: Uint8Array): Frame[] {
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    return Array.from({ length: view.getUint32(8, true) }, (_, i) => {
        const at = 32 + i * 40;
        if (view.getUint32(at + 28, true) === 0) throw new Error(`Frame ${view.getUint32(at, true)} is unreadable`);
        const offset = view.getUint32(at + 32, true);
        const length = view.getUint32(at + 36, true);
        const pixels = packet.subarray(offset, offset + length);
        return {
            width: view.getUint32(at + 4, true),
            height: view.getUint32(at + 8, true),
            offsetX: view.getInt32(at + 12, true),
            offsetY: view.getInt32(at + 16, true),
            pixels,
            rawEncoding: pixels,
        };
    });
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
        return animationFromHandle(meta);
    } finally {
        defaultCore().imageFree(meta.handle);
    }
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
export function encodeCore(anim: Animation, format: ImageEncode["format"]): Uint8Array {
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
    return defaultCore().imageEncode(bytes, {
        format,
        model: indexed ? "indexed" : "rgba",
        palette: palette ? 0 : null,
        frames,
        sequences: anim.sequences.map((s) => s.frameRefs),
        fps: anim.meta.fps ?? 0,
        actionFrame: anim.meta.actionFrame ?? 0,
        directionX: anim.meta.dirOffsetsX ?? [0, 0, 0, 0, 0, 0],
        directionY: anim.meta.dirOffsetsY ?? [0, 0, 0, 0, 0, 0],
    });
}
