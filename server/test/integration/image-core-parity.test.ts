/** Complete stored Fallout image parity, including archive entries shadowed by loose files. */
import fs from "node:fs";
import path from "node:path";
import { inflateSync } from "node:zlib";
import { isDeepStrictEqual } from "node:util";
import { describe, expect, it } from "vitest";
import { defaultCore } from "../../../binary/src/core/index";
import {
    type openImage,
    readFrmCore,
    readPalCore,
    encodeCore,
    writePalCore,
    writeFrmCore,
    animationFromHandle,
} from "../../../binary-editor/src/image/core";
import { parseFrm } from "../../../binary-editor/test/image/oracles/parse";
import { parsePal } from "../../../binary-editor/test/image/oracles/pal";
import { serializeFrm } from "../../../binary-editor/test/image/oracles/serialize";
import { splitFrmDirections } from "../../../binary-editor/test/image/oracles/split";
import { combineFrmDirections } from "../../../binary-editor/test/image/oracles/combine";
import { offsetToAnchor } from "../../../binary-editor/src/image/model/frame-anchor";
import type { IndexedAnimation } from "../../../binary-editor/src/image/model/animation";

const root = process.env.BGFORGE_IMAGE_CORPUS;
const report = process.env.BGFORGE_IMAGE_PARITY_REPORT;
if (report && !path.isAbsolute(report)) throw new Error("BGFORGE_IMAGE_PARITY_REPORT must be absolute");
const wanted = /\.(?:frm|fr[0-5]|pal)$/i;
interface Counts {
    total: number;
    tsOpened: number;
    coreOpened: number;
    tsRefused: number;
    coreRefused: number;
    coreOnlyRefusals: number;
    rawRoundtrip: number;
    editedReopen: number;
    split: number;
    anchors: number;
}
function counts(): Counts {
    return {
        total: 0,
        tsOpened: 0,
        coreOpened: 0,
        tsRefused: 0,
        coreRefused: 0,
        coreOnlyRefusals: 0,
        rawRoundtrip: 0,
        editedReopen: 0,
        split: 0,
        anchors: 0,
    };
}
function walk(dir: string): string[] {
    return fs
        .readdirSync(dir, { withFileTypes: true })
        .flatMap((entry) => {
            const file = path.join(dir, entry.name);
            return fs.statSync(file).isDirectory() ? walk(file) : [file];
        })
        .sort();
}
function same(a: unknown, b: unknown, label: string): void {
    if (!isDeepStrictEqual(a, b)) throw new Error(label);
}
function pixelsEqual(a: IndexedAnimation, b: IndexedAnimation): void {
    same(a.meta, b.meta, "metadata differs");
    same(a.sequences, b.sequences, "sequence references differ");
    same(a.palette, b.palette, "palette differs");
    same(a.frames.length, b.frames.length, "frame count differs");
    a.frames.forEach((f, i) => {
        const other = b.frames[i];
        if (!other) throw new Error("missing frame");
        same(
            [f.width, f.height, f.offsetX, f.offsetY],
            [other.width, other.height, other.offsetX, other.offsetY],
            "frame geometry differs",
        );
        if (!Buffer.from(f.pixels).equals(Buffer.from(other.pixels))) throw new Error(`frame ${i} pixels differ`);
    });
}
/** Positioned DAT2 reads avoid extracting or collapsing duplicate stored entry names. */
function datEntries(file: string, consume: (name: string, bytes: Uint8Array) => void): boolean {
    const fd = fs.openSync(file, "r");
    function read(start: number, length: number): Buffer {
        const b = Buffer.alloc(length);
        if (fs.readSync(fd, b, 0, length, start) !== length) throw new Error("short DAT read");
        return b;
    }
    try {
        const size = fs.fstatSync(fd).size;
        const footer = read(size - 8, 8);
        if (footer.readUInt32LE(4) !== size) return false;
        const tree = read(size - 8 - footer.readUInt32LE(0), footer.readUInt32LE(0));
        const count = tree.readUInt32LE(0);
        let at = 4;
        for (let i = 0; i < count; i++) {
            const n = tree.readUInt32LE(at);
            at += 4;
            const name = tree
                .subarray(at, at + n)
                .toString("latin1")
                .replaceAll("\\", "/");
            at += n;
            const compressed = tree.readUInt8(at);
            const real = tree.readUInt32LE(at + 1);
            const packed = tree.readUInt32LE(at + 5);
            const offset = tree.readUInt32LE(at + 9);
            at += 13;
            if (!wanted.test(name)) continue;
            const bytes = compressed
                ? inflateSync(read(offset, packed), { maxOutputLength: 1 << 28 })
                : read(offset, real);
            if (bytes.length !== real) throw new Error(`DAT entry size mismatch: ${name}`);
            consume(`${i}:${name}`, new Uint8Array(bytes));
        }
        if (at !== tree.length) throw new Error("DAT2 tree not fully consumed");
        return true;
    } finally {
        fs.closeSync(fd);
    }
}

describe.skipIf(!root)("complete image core parity", () => {
    it("matches every physical FRM, split member and PAL", () => {
        if (!root) throw new Error("corpus root required");
        const groups: Record<string, Counts> = {};
        const errors: string[] = [];
        const refusals: { name: string; ts: string | null; core: string | null }[] = [];
        const nonArchives: string[] = [];
        function check(group: string, name: string, bytes: Uint8Array): void {
            const ext = path.extname(name).toLowerCase();
            const c = (groups[`${group}/${ext}`] ??= counts());
            c.total++;
            let old: IndexedAnimation | ReturnType<typeof parsePal> | undefined;
            let tsError: string | null = null;
            try {
                old = ext === ".pal" ? parsePal(bytes) : parseFrm(bytes);
                c.tsOpened++;
            } catch (error) {
                c.tsRefused++;
                tsError = String(error);
            }
            const format = ext === ".pal" ? "pal" : "frm";
            const opened = defaultCore().imageOpen(bytes, format);
            if (!opened.ok) {
                c.coreRefused++;
                if (old) {
                    c.coreOnlyRefusals++;
                    errors.push(`${name}: core-only refusal`);
                }
                refusals.push({ name, ts: tsError, core: JSON.stringify(opened.diagnostics) });
                return;
            }
            c.coreOpened++;
            try {
                if (!Buffer.from(defaultCore().imageBytes(opened.value.handle)).equals(Buffer.from(bytes)))
                    throw new Error("raw roundtrip differs");
                c.rawRoundtrip++;
                if (!old) {
                    refusals.push({ name, ts: tsError, core: null });
                    return;
                }
                if (ext === ".pal") {
                    same(readPalCore(bytes), old, "PAL bytes differ");
                    const palette = readPalCore(bytes);
                    palette[1] = { r: 4, g: 8, b: 12, a: 255 };
                    const changed = writePalCore(palette, bytes);
                    same(readPalCore(changed), palette, "edited PAL reopen differs");
                    if (!Buffer.from(changed.subarray(768)).equals(Buffer.from(bytes.subarray(768))))
                        throw new Error("PAL trailing data differs after edit");
                    c.editedReopen++;
                } else {
                    const a = readFrmCore(bytes);
                    const b = parseFrm(bytes);
                    pixelsEqual(a, b);
                    if (!Buffer.from(writeFrmCore(a)).equals(Buffer.from(bytes)))
                        throw new Error("FRM projection raw roundtrip differs");
                    const packet = defaultCore().imageFrames(
                        opened.value.handle,
                        a.frames.map((_, i) => i),
                    );
                    const wire = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                    const owners = new Map<number, number>();
                    a.sequences.forEach((seq, d) =>
                        seq.frameRefs.forEach((r) => {
                            if (!owners.has(r)) owners.set(r, d);
                        }),
                    );
                    for (const [s, seq] of a.sequences.entries())
                        for (const ref of seq.frameRefs) {
                            const f = a.frames[ref];
                            const g = b.frames[ref];
                            if (!f || !g) throw new Error("missing anchor frame");
                            const owner = owners.get(ref) ?? 0;
                            same(
                                {
                                    ax:
                                        wire.getInt32(32 + ref * 40 + 20, true) / 2 +
                                        (a.meta.dirOffsetsX?.[owner] ?? 0) -
                                        (a.meta.dirOffsetsX?.[s] ?? 0),
                                    ay:
                                        wire.getInt32(32 + ref * 40 + 24, true) +
                                        (a.meta.dirOffsetsY?.[owner] ?? 0) -
                                        (a.meta.dirOffsetsY?.[s] ?? 0),
                                },
                                offsetToAnchor("frm", {
                                    ...g,
                                    dirOffsetX: b.meta.dirOffsetsX?.[s],
                                    dirOffsetY: b.meta.dirOffsetsY?.[s],
                                }),
                                "anchor differs",
                            );
                            c.anchors++;
                        }
                    if (a.frames[0] && b.frames[0]) {
                        a.frames[0].offsetX = a.frames[0].offsetX === 32767 ? 32766 : a.frames[0].offsetX + 1;
                        b.frames[0].offsetX = a.frames[0].offsetX;
                    }
                    const edited = encodeCore(a, "frm");
                    if (!Buffer.from(edited).equals(Buffer.from(serializeFrm(b))))
                        throw new Error("edited FRM wire differs");
                    pixelsEqual(readFrmCore(edited), parseFrm(edited));
                    c.editedReopen++;
                    const parts = defaultCore().imageCall<ReturnType<typeof openImage>[]>(opened.value.handle, {
                        op: "split",
                    });
                    try {
                        const expected = splitFrmDirections(parseFrm(bytes));
                        for (const [i, p] of parts.entries()) {
                            const part = defaultCore().imageBytes(p.handle);
                            const e = expected[i];
                            if (!e) throw new Error("split result missing");
                            pixelsEqual(readFrmCore(part), parseFrm(serializeFrm(e)));
                            c.split++;
                        }
                        const combined = defaultCore().imageCall<ReturnType<typeof openImage>>(0, {
                            op: "combine",
                            handles: parts.map((p) => p.handle),
                        });
                        try {
                            pixelsEqual(
                                animationFromHandle(combined),
                                combineFrmDirections(expected.map((part) => serializeFrm(part))),
                            );
                        } finally {
                            defaultCore().imageFree(combined.handle);
                        }
                        const missing = defaultCore().imageCall<ReturnType<typeof openImage>>(0, {
                            op: "combine",
                            handles: parts.map((p, i) => (i === 0 ? null : p.handle)),
                        });
                        try {
                            pixelsEqual(
                                animationFromHandle(missing),
                                combineFrmDirections(expected.map((p, i) => (i === 0 ? undefined : serializeFrm(p)))),
                            );
                        } finally {
                            defaultCore().imageFree(missing.handle);
                        }
                    } finally {
                        parts.forEach((p) => defaultCore().imageFree(p.handle));
                    }
                }
            } catch (error) {
                errors.push(`${group}/${name}: ${String(error)}`);
            } finally {
                defaultCore().imageFree(opened.value.handle);
            }
        }
        for (const area of ["tmp/games", "external"])
            for (const file of walk(path.join(root, area))) {
                const relative = path.relative(root, file).replaceAll(path.sep, "/");
                if (wanted.test(file))
                    check(
                        `loose:${relative
                            .split("/")
                            .slice(0, area === "external" ? 2 : 3)
                            .join("/")}`,
                        relative,
                        new Uint8Array(fs.readFileSync(file)),
                    );
                else if (
                    area === "tmp/games" &&
                    /(?:^|\/)fallout2\//.test(relative) &&
                    /\.dat$/i.test(file) &&
                    !/unins\d+\.dat$/i.test(file)
                ) {
                    if (!datEntries(file, (name, bytes) => check(`dat:${relative}`, name, bytes)))
                        nonArchives.push(relative);
                }
            }
        const result = { groups, refusals, nonArchives, errors };
        if (report) fs.writeFileSync(report, JSON.stringify(result, null, 2));
        expect(Object.keys(groups).length).toBeGreaterThan(0);
        expect(errors).toEqual([]);
    }, 600_000);
});
