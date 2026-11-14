/** Loose BAM v2 files resolve sibling pages before the installed namespace. */
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { openGame } from "../../../binary/src/archive/game";
import { decodeBamV2Core, serializeBamV2Core } from "../../../binary-editor/src/image/ie-v2-core";
import type { RgbaAnimation } from "../../../binary-editor/src/image/model/animation";
import type { BamV2Structure } from "../../../binary-editor/src/image/bam/v2-structure";
import type { BamV2SaveOptions, BamV2SaveResult } from "../../../binary-editor/src/image/bam/v2-serialize";
import { walk } from "./ie-image-corpus";

interface Oracle {
    isBamV2(bytes: Uint8Array): boolean;
    readBamV2Structure(bytes: Uint8Array): BamV2Structure;
    decodeBamV2(
        structure: BamV2Structure,
        resolve: (page: number) => Uint8Array | undefined,
        bytes?: Uint8Array,
    ): RgbaAnimation;
    serializeBamV2(animation: RgbaAnimation, options?: BamV2SaveOptions): BamV2SaveResult;
    pvrzResourceName(page: number): string;
}
const root = process.env.BGFORGE_IMAGE_CORPUS;
const oraclePath = process.env.BGFORGE_IMAGE_ORACLE;
const report = process.env.BGFORGE_IE_V2_LOOSE_REPORT;
if (oraclePath && !path.isAbsolute(oraclePath)) throw new Error("BGFORGE_IMAGE_ORACLE must be absolute");
if (report && !path.isAbsolute(report)) throw new Error("BGFORGE_IE_V2_LOOSE_REPORT must be absolute");
// The frozen module owns the pre-cutover signatures and is supplied only for local differential runs.
const oracle = oraclePath ? (createRequire(import.meta.url)(oraclePath) as Oracle) : undefined;
function same(a: RgbaAnimation, b: RgbaAnimation): void {
    expect(a.sequences).toEqual(b.sequences);
    expect(a.meta).toEqual(b.meta);
    expect(a.frames.length).toBe(b.frames.length);
    a.frames.forEach((f, i) => {
        const other = b.frames[i]!;
        expect([f.width, f.height, f.offsetX, f.offsetY, f.sourceBlocks]).toEqual([
            other.width,
            other.height,
            other.offsetX,
            other.offsetY,
            other.sourceBlocks,
        ]);
        expect(Buffer.from(f.pixels).equals(Buffer.from(other.pixels))).toBe(true);
    });
}
describe.skipIf(!root || !oracle)("loose BAM v2 sibling-page parity", () => {
    it("checks every loose file in its own directory and preserves each page source", () => {
        if (!root || !oracle) throw new Error("Corpus root and frozen oracle required");
        const games = new Map<string, ReturnType<typeof openGame>>();
        const records: {
            file: string;
            frames: number;
            pages: { page: number; source: string; digest: string }[];
            editedReopen: boolean;
        }[] = [];
        try {
            for (const file of [path.join(root, "tmp/games"), path.join(root, "external")].flatMap((dir) =>
                walk(dir),
            )) {
                if (!/\.bam$/i.test(file)) continue;
                const bytes = new Uint8Array(fs.readFileSync(file));
                if (!oracle.isBamV2(bytes)) continue;
                const relative = path.relative(root, file).replaceAll("\\", "/");
                const gameName = /^tmp\/games\/([^/]+)/.exec(relative)?.[1];
                const siblings = new Map(
                    fs
                        .readdirSync(path.dirname(file))
                        .map((name) => [name.toLowerCase(), path.join(path.dirname(file), name)]),
                );
                const pages = new Map<number, Uint8Array>();
                const origins = new Map<number, string>();
                const resolve = (page: number): Uint8Array | undefined => {
                    const cached = pages.get(page);
                    if (cached) return cached;
                    const name = oracle.pvrzResourceName(page);
                    const sibling = siblings.get(name.toLowerCase());
                    let value: Uint8Array | undefined;
                    if (sibling) {
                        value = new Uint8Array(fs.readFileSync(sibling));
                        origins.set(page, "sibling");
                    } else if (gameName) {
                        let game = games.get(gameName);
                        if (!game) {
                            game = openGame(path.join(root, "tmp/games", gameName));
                            games.set(gameName, game);
                        }
                        const resref = name.slice(0, -5);
                        if (game.canRead(resref, "pvrz")) {
                            value = game.read(resref, "pvrz");
                            origins.set(page, "install");
                        }
                    }
                    if (value) pages.set(page, value);
                    return value;
                };
                const old = oracle.decodeBamV2(oracle.readBamV2Structure(bytes), resolve, bytes);
                const current = decodeBamV2Core(bytes, resolve);
                expect(current.diagnostics, relative).toEqual([]);
                same(old, current);
                const unchanged = serializeBamV2Core(current, { emitUnchangedPages: true });
                expect(Buffer.from(unchanged.bam).equals(Buffer.from(bytes))).toBe(true);
                for (const page of unchanged.pages)
                    expect(Buffer.from(page.bytes).equals(Buffer.from(resolve(page.page)!))).toBe(true);
                const edited = {
                    ...current,
                    sourceBytes: undefined,
                    frames: current.frames.map((f) => ({
                        ...f,
                        sourceBlocks: undefined,
                        pixels: new Uint8Array(f.pixels),
                    })),
                };
                const first = edited.frames.find((f) => f.pixels.length > 0);
                if (first) first.pixels[0] = (first.pixels[0] ?? 0) ^ 127;
                const actual = serializeBamV2Core(edited, { basePage: 40000 });
                const expected = oracle.serializeBamV2(edited, { basePage: 40000 });
                expect(Buffer.from(actual.bam).equals(Buffer.from(expected.bam))).toBe(true);
                const actualPages = new Map(actual.pages.map((p) => [p.page, p.bytes]));
                const expectedPages = new Map(expected.pages.map((p) => [p.page, p.bytes]));
                same(
                    oracle.decodeBamV2(oracle.readBamV2Structure(expected.bam), (p) => expectedPages.get(p)),
                    decodeBamV2Core(actual.bam, (p) => actualPages.get(p)),
                );
                records.push({
                    file: relative,
                    frames: current.frames.length,
                    pages: [...pages].map(([page, data]) => ({
                        page,
                        source: origins.get(page)!,
                        digest: createHash("sha256").update(data).digest("hex"),
                    })),
                    editedReopen: true,
                });
            }
        } finally {
            for (const game of games.values()) game.close();
        }
        if (report) fs.writeFileSync(report, `${JSON.stringify(records, null, 2)}\n`);
        expect(records.length).toBeGreaterThan(0);
    }, 180000);
});
