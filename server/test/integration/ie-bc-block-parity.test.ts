/** Compare all sixteen decoded pixels of every BC block, including edge padding. */
import fs from "node:fs";
import path from "node:path";
import { inflateSync } from "node:zlib";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { describe, expect, it } from "vitest";
import { decodeBcCore } from "../../../binary-editor/src/image/ie-v2-core";
import { MAX_INFLATED_BYTES } from "../../../binary-editor/src/image/limits";
import { enumerate, type Exclusion } from "./ie-image-corpus";

interface Oracle {
    decodeBc1(blocks: Uint8Array, width: number, height: number): Uint8Array;
    decodeBc3(blocks: Uint8Array, width: number, height: number): Uint8Array;
}
const root = process.env.BGFORGE_IMAGE_CORPUS;
const oraclePath = process.env.BGFORGE_IMAGE_ORACLE;
const report = process.env.BGFORGE_BC_BLOCK_REPORT;
if (oraclePath && !path.isAbsolute(oraclePath)) throw new Error("BGFORGE_IMAGE_ORACLE must be absolute");
if (report && !path.isAbsolute(report)) throw new Error("BGFORGE_BC_BLOCK_REPORT must be absolute");
// A pre-cutover module supplies the independent block decoders for this optional corpus tier.
const oracle = oraclePath ? (createRequire(import.meta.url)(oraclePath) as Oracle) : undefined;
describe.skipIf(!root || !oracle)("stored BC block parity", () => {
    it("compares every block pixel across loose, stored and KEY PVRZ records", () => {
        if (!root || !oracle) throw new Error("Corpus root and frozen block decoders required");
        const groups: Record<string, { pvrz: number; blocks: number; pixels: number; partialEdges: number }> = {};
        const cache = new Map<string, { blocks: number; partial: boolean }>();
        const errors: { name: string; reason: string }[] = [];
        const exclusions: Exclusion[] = [];
        let visits = 0;
        const progress = (line: string): void => {
            if (report) fs.appendFileSync(`${report}.progress.log`, `${line}\n`);
        };
        enumerate(
            root,
            (member) => {
                const group = (groups[member.group] ??= { pvrz: 0, blocks: 0, pixels: 0, partialEdges: 0 });
                group.pvrz++;
                const digest = createHash("sha256").update(member.bytes).digest("hex");
                let value = cache.get(digest);
                if (!value) {
                    try {
                        const raw = inflateSync(member.bytes.subarray(4), { maxOutputLength: MAX_INFLATED_BYTES });
                        const view = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
                        const width = view.getUint32(28, true);
                        const height = view.getUint32(24, true);
                        const code = view.getUint32(8, true);
                        if (code !== 7 && code !== 11) throw new Error(`Unsupported BC format ${code}`);
                        const format = code === 7 ? "bc1" : "bc3",
                            stride = code === 7 ? 8 : 16;
                        const count = Math.ceil(width / 4) * Math.ceil(height / 4);
                        const data = raw.subarray(52 + view.getUint32(48, true));
                        if (data.length < count * stride) throw new Error("Truncated BC block table");
                        for (let first = 0; first < count; first += 65536) {
                            const n = Math.min(65536, count - first);
                            const blocks = data.subarray(first * stride, (first + n) * stride);
                            // A strip preserves block order while exposing padding pixels without exceeding a frame's cap.
                            const expected = (format === "bc1" ? oracle.decodeBc1 : oracle.decodeBc3)(blocks, n * 4, 4);
                            const actual = decodeBcCore(blocks, n * 4, 4, format);
                            if (!Buffer.from(actual).equals(Buffer.from(expected)))
                                throw new Error(`BC pixels differ at block batch ${first}`);
                        }
                        value = { blocks: count, partial: width % 4 !== 0 || height % 4 !== 0 };
                        cache.set(digest, value);
                    } catch (error) {
                        errors.push({
                            name: member.name,
                            reason: error instanceof Error ? error.message : String(error),
                        });
                    }
                }
                if (value) {
                    group.blocks += value.blocks;
                    group.pixels += value.blocks * 16;
                    if (value.partial) group.partialEdges++;
                }
                visits++;
                if (visits % 100 === 0) progress(`PVRZ ${visits}, unique ${cache.size}, errors ${errors.length}`);
            },
            exclusions,
            progress,
            ["pvrz"],
        );
        if (report)
            fs.writeFileSync(
                report,
                `${JSON.stringify({ groups, unique: cache.size, errors, exclusions }, null, 2)}\n`,
            );
        expect(errors).toEqual([]);
    }, 600000);
});
