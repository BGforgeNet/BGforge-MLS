/** Exhaustive PVRZ and BAM v2 parity across loose files and stored archive namespaces. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { isDeepStrictEqual } from "node:util";
import { describe, expect, it } from "vitest";
import { openGame } from "../../../binary/src/archive/game";
import type { BamV2Structure } from "../../../binary-editor/src/image/bam/v2-structure";
import type { BamV2SaveOptions, BamV2SaveResult } from "../../../binary-editor/src/image/bam/v2-serialize";
import type { PvrTexture } from "../../../binary-editor/src/image/pvrz/texture";
import {
    decodeBamV2Core,
    decodeBamV2FramesCore,
    decodePvrzCore,
    readBamV2StructureCore,
    serializeBamV2Core,
} from "../../../binary-editor/src/image/ie-v2-core";
import { enumerate, type Exclusion, type Member } from "./ie-image-corpus";
import type { RgbaAnimation } from "../../../binary-editor/src/image/model/animation";

const root = process.env.BGFORGE_IMAGE_CORPUS;
const report = process.env.BGFORGE_IE_V2_REPORT;
const oraclePath = process.env.BGFORGE_IMAGE_ORACLE;
if (oraclePath && !path.isAbsolute(oraclePath)) throw new Error("BGFORGE_IMAGE_ORACLE must be absolute");
interface Oracle {
    decodePvrz(bytes: Uint8Array): PvrTexture;
    isBamV2(bytes: Uint8Array): boolean;
    readBamV2Structure(bytes: Uint8Array): BamV2Structure;
    decodeBamV2(
        structure: BamV2Structure,
        resolve: (page: number) => Uint8Array | undefined,
        source?: Uint8Array,
    ): RgbaAnimation;
    serializeBamV2(animation: RgbaAnimation, options?: BamV2SaveOptions): BamV2SaveResult;
    pvrzResourceName(page: number): string;
}
// The frozen module keeps the pre-cutover signatures outside the shipping dependency graph.
const oracle = oraclePath ? (createRequire(import.meta.url)(oraclePath) as Oracle) : undefined;
if (report && !path.isAbsolute(report)) throw new Error("BGFORGE_IE_V2_REPORT must be absolute");
interface Counts {
    pvrz: number;
    bc1: number;
    bc3: number;
    blocks: number;
    bamv2: number;
    frames: number;
    selected: number;
    unchanged: number;
    reused: number;
    repacked: number;
    tsRefused: number;
    coreOnlyRefusals: number;
}
function counts(): Counts {
    return {
        pvrz: 0,
        bc1: 0,
        bc3: 0,
        blocks: 0,
        bamv2: 0,
        frames: 0,
        selected: 0,
        unchanged: 0,
        reused: 0,
        repacked: 0,
        tsRefused: 0,
        coreOnlyRefusals: 0,
    };
}
function equal(a: unknown, b: unknown, why: string): void {
    if (!isDeepStrictEqual(a, b)) throw new Error(why);
}
function same(a: Uint8Array, b: Uint8Array, why: string): void {
    if (!Buffer.from(a).equals(Buffer.from(b))) throw new Error(why);
}
class ReferenceRefusedError extends Error {
    override readonly name = "ReferenceRefusedError";
}
function pixels(a: RgbaAnimation, b: RgbaAnimation): void {
    equal(a.frames.length, b.frames.length, "Frame count differs");
    equal(a.meta, b.meta, "Animation metadata differs");
    equal(a.sequences, b.sequences, "Cycles differ");
    a.frames.forEach((f, i) => {
        const g = b.frames[i]!;
        equal(
            [f.width, f.height, f.offsetX, f.offsetY, f.sourceBlocks],
            [g.width, g.height, g.offsetX, g.offsetY, g.sourceBlocks],
            `Frame ${i} metadata differs`,
        );
        same(f.pixels, g.pixels, `Frame ${i} pixels differ`);
    });
}
describe.skipIf(!root || !oracle)("exhaustive PVRZ and BAM v2 parity", () => {
    it("compares blocks, frames, unchanged bundles, edited writes and selected pages", () => {
        if (!root || !oracle) throw new Error("Corpus root and frozen oracle required");
        const { decodePvrz, isBamV2, readBamV2Structure, decodeBamV2, serializeBamV2, pvrzResourceName } = oracle;
        const groups: Record<string, Counts> = {};
        const exclusions: Exclusion[] = [];
        const errors: { name: string; reason: string }[] = [];
        const cache = new Map<string, Counts>();
        const games = new Map<string, ReturnType<typeof openGame>>();
        const progress = (line: string): void => {
            if (report) fs.appendFileSync(`${report}.progress.log`, `${line}\n`);
        };
        let visits = 0;
        function consume(member: Member): void {
            const pvrz = /\.pvrz(?:$|:)/i.test(member.name);
            if (!pvrz && !isBamV2(member.bytes)) return;
            const group = (groups[member.group] ??= counts());
            const own = counts();
            if (pvrz) own.pvrz++;
            else own.bamv2++;
            const context = pvrz
                ? ""
                : `${member.group}:${member.group.startsWith("loose:") ? path.dirname(member.name) : ""}`;
            const key = `${context}:${createHash("sha256").update(member.bytes).digest("hex")}`;
            let verdict = cache.get(key);
            if (!verdict) {
                verdict = own;
                try {
                    if (pvrz) {
                        let old: ReturnType<typeof decodePvrz>;
                        try {
                            old = decodePvrz(member.bytes);
                        } catch {
                            verdict.tsRefused++;
                            throw new ReferenceRefusedError();
                        }
                        let actual: ReturnType<typeof decodePvrzCore>;
                        try {
                            actual = decodePvrzCore(member.bytes);
                        } catch (error) {
                            verdict.coreOnlyRefusals++;
                            throw error;
                        }
                        equal(
                            [actual.width, actual.height, actual.format],
                            [old.width, old.height, old.format],
                            "PVRZ metadata differs",
                        );
                        same(actual.rgba, old.rgba, "PVRZ BC block pixels differ");
                        verdict[old.format]++;
                        verdict.blocks += Math.ceil(old.width / 4) * Math.ceil(old.height / 4);
                    } else {
                        const supplied = new Map<number, Uint8Array | undefined>();
                        const resolve = (page: number): Uint8Array | undefined => {
                            if (supplied.has(page)) return supplied.get(page);
                            const relative = member.name.split("#")[0]!;
                            const gameName = /^(?:tmp\/games\/)([^/]+)/.exec(relative)?.[1];
                            let bytes: Uint8Array | undefined;
                            if (member.group.startsWith("loose:")) {
                                const dir = path.dirname(path.join(root!, relative));
                                const found = fs
                                    .readdirSync(dir)
                                    .find((n) => n.toLowerCase() === pvrzResourceName(page).toLowerCase());
                                if (found) bytes = new Uint8Array(fs.readFileSync(path.join(dir, found)));
                            }
                            if (!bytes && gameName) {
                                let game = games.get(gameName);
                                if (!game) {
                                    game = openGame(path.join(root!, "tmp/games", gameName));
                                    games.set(gameName, game);
                                }
                                const name = pvrzResourceName(page).slice(0, -5);
                                if (game.canRead(name, "pvrz")) bytes = game.read(name, "pvrz");
                            }
                            supplied.set(page, bytes);
                            return bytes;
                        };
                        const structure = readBamV2Structure(member.bytes);
                        const actualStructure = readBamV2StructureCore(member.bytes);
                        equal(
                            { ...actualStructure, diagnostics: undefined },
                            { ...structure, diagnostics: undefined },
                            "BAM v2 tables differ",
                        );
                        let old: RgbaAnimation;
                        try {
                            old = decodeBamV2(structure, resolve, member.bytes);
                        } catch {
                            verdict.tsRefused++;
                            decodeBamV2Core(member.bytes, resolve);
                            throw new ReferenceRefusedError();
                        }
                        let actual: ReturnType<typeof decodeBamV2Core>;
                        try {
                            actual = decodeBamV2Core(member.bytes, resolve);
                        } catch (error) {
                            verdict.coreOnlyRefusals++;
                            throw error;
                        }
                        equal(actual.diagnostics, [], "Core diagnosed a TS-readable BAM v2");
                        pixels(old, actual);
                        verdict.frames = old.frames.length;
                        const selected = decodeBamV2FramesCore(member.bytes, [0], resolve);
                        if (old.frames.length) {
                            same(selected.frames.get(0)!.pixels, old.frames[0]!.pixels, "Selected frame differs");
                            verdict.selected++;
                        }
                        const untouched = serializeBamV2Core(actual, { emitUnchangedPages: true });
                        same(untouched.bam, member.bytes, "Unchanged BAM bytes differ");
                        equal(
                            untouched.pages.map((p) => p.page).sort((a, b) => a - b),
                            structure.requiredPages,
                            "Retained page list differs",
                        );
                        for (const p of untouched.pages) same(p.bytes, resolve(p.page)!, "Unchanged PVRZ bytes differ");
                        equal(serializeBamV2Core(actual).pages, [], "Unchanged save repacks pages");
                        verdict.unchanged++;
                        const reuse = {
                            ...actual,
                            sourceBytes: undefined,
                            frames: actual.frames.map((f, i) => ({
                                ...f,
                                offsetX: i === 0 ? (f.offsetX === 32767 ? 32766 : f.offsetX + 1) : f.offsetX,
                            })),
                        };
                        const reused = serializeBamV2Core(reuse);
                        equal(reused.pages, [], "Metadata edit repacks pages");
                        pixels(
                            decodeBamV2(readBamV2Structure(serializeBamV2(reuse).bam), resolve),
                            decodeBamV2Core(reused.bam, resolve),
                        );
                        verdict.reused++;
                        const edited = {
                            ...actual,
                            sourceBytes: undefined,
                            frames: actual.frames.map((f) => ({
                                ...f,
                                sourceBlocks: undefined,
                                pixels: new Uint8Array(f.pixels),
                            })),
                        };
                        const changed = edited.frames.find((f) => f.pixels.length > 0);
                        if (changed) changed.pixels[0] = (changed.pixels[0] ?? 0) ^ 127;
                        const written = serializeBamV2Core(edited, { basePage: 40000 });
                        const expected = serializeBamV2(edited, { basePage: 40000 });
                        same(written.bam, expected.bam, "Repacked BAM table bytes differ");
                        const newPages = new Map(written.pages.map((p) => [p.page, p.bytes]));
                        const oldPages = new Map(expected.pages.map((p) => [p.page, p.bytes]));
                        pixels(
                            decodeBamV2(readBamV2Structure(expected.bam), (p) => oldPages.get(p)),
                            decodeBamV2Core(written.bam, (p) => newPages.get(p)),
                        );
                        verdict.repacked++;
                    }
                } catch (error) {
                    if (!(error instanceof ReferenceRefusedError))
                        errors.push({
                            name: member.name,
                            reason: error instanceof Error ? error.message : String(error),
                        });
                }
                cache.set(key, verdict);
            }
            for (const field of Object.keys(group) as (keyof Counts)[]) group[field] += verdict[field];
            visits++;
            if (visits % 100 === 0) progress(`resources ${visits}, unique ${cache.size}, errors ${errors.length}`);
        }
        try {
            enumerate(root, consume, exclusions, progress, ["bam", "pvrz"]);
        } finally {
            for (const game of games.values()) game.close();
        }
        if (report)
            fs.writeFileSync(
                report,
                `${JSON.stringify({ groups, unique: cache.size, errors, exclusions }, null, 2)}\n`,
            );
        expect(errors).toEqual([]);
        expect(Object.values(groups).reduce((n, c) => n + c.coreOnlyRefusals, 0)).toBe(0);
    }, 3600000);
});
