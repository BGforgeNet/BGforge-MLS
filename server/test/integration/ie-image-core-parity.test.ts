/** IE image adapter consistency, including shadowed archive copies and backup KEY namespaces. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { isDeepStrictEqual } from "node:util";
import { describe, expect, it } from "vitest";
import { defaultCore } from "../../../binary/src/core/index";
import { parseBamV1 } from "../../../binary-editor/src/image/bam/parse";
import { decodeBamc, isBamc } from "../../../binary-editor/src/image/bam/bamc";
import { readBmpRgba, readBmpPalette } from "../../../binary-editor/src/image/bmp/parse";
import {
    parseGradientTable,
    applyCreatureColors,
    creatureColorsAt,
} from "../../../binary-editor/src/image/palette/creature-colors";
import {
    applyCreatureCore,
    parseGradientCore,
    parseBamCore,
    serializeBamCore,
    readBmpPaletteCore,
} from "../../../binary-editor/src/image/ie-core";
import { modelInput, packetFrames, packetPalette } from "../../../binary-editor/src/image/core";
import type { IndexedAnimation, Rgba } from "../../../binary-editor/src/image/model/animation";
import { openGame } from "../../../binary/src/archive/game";
import { enumerate, type Exclusion, type Member } from "./ie-image-corpus";

const root = process.env.BGFORGE_IMAGE_CORPUS;
const phase = process.env.BGFORGE_IE_IMAGE_PHASE ?? "all";
if (phase !== "all" && phase !== "bytes") throw new Error("BGFORGE_IE_IMAGE_PHASE must be all or bytes");
const report = process.env.BGFORGE_IE_IMAGE_REPORT;
if (report && !path.isAbsolute(report)) throw new Error("BGFORGE_IE_IMAGE_REPORT must be absolute");
interface Counts {
    total: number;
    eagerOpened: number;
    coreOpened: number;
    eagerRefused: number;
    coreRefused: number;
    coreOnlyRefusals: number;
    rawRoundtrip: number;
    pixels: number;
    editedReopen: number;
    writeExcluded: number;
    v2: number;
}
const counts = (): Counts => ({
    total: 0,
    eagerOpened: 0,
    coreOpened: 0,
    eagerRefused: 0,
    coreRefused: 0,
    coreOnlyRefusals: 0,
    rawRoundtrip: 0,
    pixels: 0,
    editedReopen: 0,
    writeExcluded: 0,
    v2: 0,
});
function equal(a: unknown, b: unknown, reason: string): void {
    if (!isDeepStrictEqual(a, b)) throw new Error(reason);
}
function byteEqual(a: Uint8Array, b: Uint8Array, reason: string): void {
    if (!Buffer.from(a).equals(Buffer.from(b))) throw new Error(reason);
}
interface Verdict {
    eagerError: string | null;
    coreError: string | null;
    error: string | null;
    v2: boolean;
    edited: boolean;
    writeReason: string | null;
}

function compare(bytes: Uint8Array, bmp: boolean, palettes: Map<string, Rgba[]>): Verdict {
    const result: Verdict = {
        eagerError: null,
        coreError: null,
        error: null,
        v2: false,
        edited: false,
        writeReason: null,
    };
    if (!bmp && Buffer.from(bytes.subarray(0, 8)).toString("ascii") === "BAM V2  ") {
        result.v2 = true;
        return result;
    }
    let old: IndexedAnimation | ReturnType<typeof readBmpRgba> | undefined;
    try {
        old = bmp ? readBmpRgba(bytes) : parseBamV1(isBamc(bytes) ? decodeBamc(bytes) : bytes);
    } catch (error) {
        result.eagerError = String(error);
    }
    const opened = defaultCore().imageOpen(bytes, bmp ? "bmp" : "bam");
    if (!opened.ok) {
        result.coreError = JSON.stringify(opened.diagnostics);
        if (old) result.error = "core-only refusal";
        return result;
    }
    const meta = opened.value;
    try {
        byteEqual(defaultCore().imageBytes(meta.handle), bytes, "raw byte round trip differs");
        if (bmp) {
            const actualPalette = packetPalette(defaultCore().imageFrames(meta.handle, []))
                ?.slice(0, meta.paletteLength ?? 0)
                .map((c) => ({ ...c, a: 255 }));
            equal(actualPalette, readBmpPalette(bytes), "BMP palette differs");
            equal(readBmpPaletteCore(bytes), readBmpPalette(bytes), "Direct BMP palette differs");
        }
        if (!old) return result;
        const wanted = meta.frames.map((_, i) => i);
        const packed = defaultCore().imageFrames(meta.handle, wanted);
        const frames = packetFrames(packed);
        if (bmp) {
            const expected = old as ReturnType<typeof readBmpRgba>;
            equal([frames[0]?.width, frames[0]?.height], [expected.width, expected.height], "BMP dimensions differ");
            byteEqual(frames[0]!.pixels, expected.rgba, "BMP pixels differ");
            const edited = new Uint8Array(expected.rgba);
            edited[0] = (edited[0] ?? 0) ^ 1;
            const input = {
                format: "bmp" as const,
                model: "rgba" as const,
                palette: null,
                frames: [
                    {
                        width: expected.width,
                        height: expected.height,
                        offsetX: 0,
                        offsetY: 0,
                        start: 0,
                        length: edited.length,
                    },
                ],
            };
            const output = defaultCore().imageEncode(edited, input);
            byteEqual(readBmpRgba(output).rgba, edited, "Eager edited BMP reopen differs");
            reopen(
                output,
                "bmp",
                [{ pixels: edited, width: expected.width, height: expected.height, offsetX: 0, offsetY: 0 }],
                [],
            );
        } else {
            const expected = old as IndexedAnimation;
            const projected = parseBamCore(bytes);
            equal(projected.palette, expected.palette, "Full BAM packet palette differs");
            equal(projected.sequences, expected.sequences, "Full BAM packet sequences differ");
            equal(projected.frames.length, expected.frames.length, "Full BAM packet frame count differs");
            for (const [i, f] of projected.frames.entries()) {
                const e = expected.frames[i]!;
                equal(
                    [f.width, f.height, f.offsetX, f.offsetY, f.rleEncoded],
                    [e.width, e.height, e.offsetX, e.offsetY, e.rleEncoded],
                    "Full BAM packet geometry or encoding differs",
                );
                byteEqual(f.pixels, e.pixels, "Full BAM packet pixels differ");
                byteEqual(f.rawEncoding!, e.rawEncoding!, "Deferred BAM encoded spans differ");
            }
            const selected = projected.frames.findIndex((f) => f.pixels.length > 0);
            if (selected !== -1) {
                const pixels = projected.frames[selected]!.pixels;
                const original = pixels[0]!;
                pixels[0] = original ^ 1;
                for (const [i, f] of projected.frames.entries()) {
                    if (i !== selected)
                        byteEqual(f.pixels, expected.frames[i]!.pixels, "Editing one BAM frame changes another");
                }
                pixels[0] = original;
            }
            byteEqual(serializeBamCore(projected, isBamc(bytes)), bytes, "Full BAM packet unchanged bytes differ");
            equal(
                meta.sequences,
                expected.sequences.map((s) => s.frameRefs),
                "BAM cycles differ",
            );
            equal(meta.transparentIndex, expected.meta.transparentIndex, "transparent index differs");
            const palette = packetPalette(packed)!;
            equal(palette, expected.palette, "BAM palette bytes or alpha differ");
            const key = JSON.stringify(palette);
            palettes.set(key, palette);
            equal(frames.length, expected.frames.length, "BAM frame count differs");
            const wire = new DataView(packed.buffer, packed.byteOffset, packed.byteLength);
            for (const [i, f] of frames.entries()) {
                const e = expected.frames[i]!;
                equal(
                    [f.width, f.height, f.offsetX, f.offsetY],
                    [e.width, e.height, e.offsetX, e.offsetY],
                    `BAM frame ${i} geometry differs`,
                );
                equal(
                    [wire.getInt32(32 + i * 40 + 20, true), wire.getInt32(32 + i * 40 + 24, true)],
                    [e.offsetX * 2, e.offsetY],
                    `BAM frame ${i} anchors differ`,
                );
                equal(meta.frames[i]?.rleEncoded, e.rleEncoded, `BAM frame ${i} encoding flag differs`);
                byteEqual(f.pixels, e.pixels, `BAM frame ${i} pixels differ`);
                byteEqual(
                    defaultCore().imageData(meta.handle, { op: "raw-frame", index: i }),
                    e.rawEncoding!,
                    `BAM frame ${i} raw encoding differs`,
                );
            }
            const valid = expected.sequences.every((s) => s.frameRefs.every((i) => i < expected.frames.length));
            if (!valid) {
                result.writeReason = "invalid source frame references";
                return result;
            }
            if (!expected.frames.length) {
                result.writeReason = "empty frame pool";
                return result;
            }
            const edit = expected.frames[0]!;
            edit.offsetX = edit.offsetX === 32767 ? 32766 : edit.offsetX + 1;
            if (edit.pixels.length) edit.pixels[0] = (edit.pixels[0] ?? 0) ^ 1;
            const input = modelInput(expected, isBamc(bytes) ? "bamc" : "bam");
            const output = defaultCore().imageEncode(input.bytes, {
                ...input.options,
                transparentIndex: expected.meta.transparentIndex ?? 0,
                rle: expected.frames.map((f) => f.rleEncoded ?? false),
            });
            const ts = parseBamV1(isBamc(output) ? decodeBamc(output) : output);
            for (const [i, f] of expected.frames.entries())
                byteEqual(ts.frames[i]!.pixels, f.pixels, `Eager edited BAM frame ${i} differs`);
            equal(
                ts.frames.map((f) => f.offsetX),
                expected.frames.map((f) => f.offsetX),
                "Eager edited BAM centres differ",
            );
            reopen(output, "bam", expected.frames, expected.palette);
        }
        result.edited = true;
    } catch (error) {
        result.error = String(error);
    } finally {
        defaultCore().imageFree(meta.handle);
    }
    return result;
}
function reopen(
    bytes: Uint8Array,
    format: "bam" | "bmp",
    expected: readonly { width: number; height: number; offsetX: number; offsetY: number; pixels: Uint8Array }[],
    palette: readonly Rgba[],
): void {
    const result = defaultCore().imageOpen(bytes, format);
    if (!result.ok) throw new Error("Edited core reopen refused");
    try {
        const packet = defaultCore().imageFrames(
            result.value.handle,
            expected.map((_, i) => i),
        );
        const frames = packetFrames(packet);
        for (const [i, e] of expected.entries()) {
            equal(
                [frames[i]?.width, frames[i]?.height, frames[i]?.offsetX, frames[i]?.offsetY],
                [e.width, e.height, e.offsetX, e.offsetY],
                "Edited core geometry differs",
            );
            byteEqual(frames[i]!.pixels, e.pixels, "Edited core pixels differ");
        }
        if (format === "bam") equal(packetPalette(packet), palette, "Edited palette differs");
    } finally {
        defaultCore().imageFree(result.value.handle);
    }
}

describe.skipIf(!root)("exhaustive IE image parity", () => {
    it("compares loose, physical archives, every KEY namespace and install creature palettes", () => {
        if (!root) throw new Error("Corpus root required");
        const groups: Record<string, Counts> = {};
        const errors: { name: string; reason: string }[] = [];
        const refusals: { name: string; ts: string | null; core: string | null }[] = [];
        const exclusions: Exclusion[] = [];
        const cache = new Map<string, Verdict>();
        const palettes = new Map<string, Rgba[]>();
        const progress = (line: string): void => {
            if (report) fs.appendFileSync(`${report}.progress.log`, `${line}\n`);
        };
        let visits = 0;
        function consume(member: Member): void {
            const bmp = /\.bmp(?:$|:)/i.test(member.name);
            const c = (groups[`${member.group}/${bmp ? "bmp" : "bam"}`] ??= counts());
            c.total++;
            const digest = `${bmp}:${createHash("sha256").update(member.bytes).digest("hex")}`;
            let verdict = cache.get(digest);
            if (!verdict) {
                verdict = compare(member.bytes, bmp, palettes);
                cache.set(digest, verdict);
            }
            if (verdict.v2) {
                c.v2++;
                exclusions.push({ group: member.group, name: member.name, reason: "BAM v2: outside scope" });
                return;
            }
            if (verdict.eagerError) c.eagerRefused++;
            else c.eagerOpened++;
            if (verdict.coreError) c.coreRefused++;
            else {
                c.coreOpened++;
                c.rawRoundtrip++;
            }
            if (verdict.coreError && !verdict.eagerError) c.coreOnlyRefusals++;
            if (verdict.eagerError || verdict.coreError)
                refusals.push({ name: member.name, ts: verdict.eagerError, core: verdict.coreError });
            if (verdict.error) errors.push({ name: member.name, reason: verdict.error });
            else if (!verdict.eagerError && !verdict.coreError) c.pixels++;
            if (verdict.edited) c.editedReopen++;
            if (verdict.writeReason) {
                c.writeExcluded++;
                exclusions.push({ group: member.group, name: member.name, reason: verdict.writeReason });
            }
            visits++;
            if (visits % 1000 === 0) progress(`images ${visits}, unique ${cache.size}, errors ${errors.length}`);
        }
        enumerate(root, consume, exclusions, progress);
        const creature: Record<
            string,
            { palettes: number; selections: number; rangeValues: number[]; comparisons: number }
        > = {};
        if (phase === "bytes")
            progress(
                "creature comparisons excluded by explicit byte-only phase; retain the separate complete colour evidence",
            );
        for (const entry of phase === "all"
            ? fs.readdirSync(path.join(root, "tmp/games"), { withFileTypes: true })
            : []) {
            const dir = path.join(root, "tmp/games", entry.name);
            if (!fs.existsSync(path.join(dir, "chitin.key"))) continue;
            const game = openGame(dir);
            try {
                if (!game.canRead("MPALETTE", "bmp")) {
                    exclusions.push({
                        group: `creature:${entry.name}`,
                        name: "MPALETTE.bmp",
                        reason: "no installed gradient table",
                    });
                    continue;
                }
                const bmp = game.read("MPALETTE", "bmp");
                const table = parseGradientTable(bmp);
                equal(parseGradientCore(bmp), table, "Gradient table differs");
                const selections = new Map<string, ReturnType<typeof creatureColorsAt>>();
                for (const r of game.list().filter((resource) => resource.ext === "cre")) {
                    if (!game.canRead(r.resref, r.type)) {
                        exclusions.push({
                            group: `creature:${entry.name}`,
                            name: `${r.resref}.cre`,
                            reason: "resource unavailable",
                        });
                        continue;
                    }
                    const bytes = game.read(r.resref, r.type);
                    if (bytes.length < 51) {
                        errors.push({ name: `${entry.name}:${r.resref}.cre`, reason: "CRE colour fields truncated" });
                        continue;
                    }
                    const colors = creatureColorsAt((i) => bytes[44 + i]!);
                    selections.set(JSON.stringify(colors), colors);
                }
                const ranges = ["metal", "minor", "major", "skin", "leather", "armor", "hair"] as const;
                const used = ranges.map((range) =>
                    [...new Set([...selections.values()].map((colors) => colors[range]))].sort((a, b) => a - b),
                );
                const c = (creature[entry.name] = {
                    palettes: palettes.size,
                    selections: selections.size,
                    rangeValues: used.map((v) => v.length),
                    comparisons: 0,
                });
                // Ranges are independent. Cover every used index in each range, including combinations
                // from distinct creatures, without repeating the same range value for every CRE tuple.
                const cover = Array.from({ length: Math.max(...used.map((v) => v.length), 1) }, (_, i) =>
                    creatureColorsAt((r) => used[r]?.[i % Math.max(used[r]?.length ?? 0, 1)] ?? 0),
                );
                progress(
                    `creature ${entry.name}: ${palettes.size} palettes, ${selections.size} selections, ${cover.length} covering rows`,
                );
                for (const palette of palettes.values())
                    for (const colors of cover) {
                        equal(
                            applyCreatureCore(palette, table, colors),
                            applyCreatureColors(palette, table, colors),
                            "Creature palette differs",
                        );
                        c.comparisons++;
                        if (c.comparisons % 10000 === 0)
                            progress(`creature ${entry.name}: ${c.comparisons} comparisons`);
                    }
            } finally {
                game.close();
            }
            progress(`creature ${entry.name}`);
        }
        if (report)
            fs.writeFileSync(
                report,
                JSON.stringify({ phase, groups, unique: cache.size, creature, errors, refusals, exclusions }, null, 2),
            );
        expect(Object.values(groups).reduce((n, c) => n + c.total, 0)).toBeGreaterThan(100000);
        expect(Object.values(groups).reduce((n, c) => n + c.coreOnlyRefusals, 0)).toBe(0);
        expect(errors).toEqual([]);
    }, 3600000);
});
