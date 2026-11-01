// Compares the Rust CRE round trip (`fgbin cre roundtrip` report) with the TypeScript parser and serializer over the
// dumped corpus. Fails on a one-sided refusal outside the named class, any file where the two outputs differ, and a
// control the two do not both refuse. The named class: creatures with a zero-count section whose stored offset lies
// past the end of the file, which the TypeScript parser refuses and the Rust decoder reads (its policy for an empty
// section), recorded as a TypeScript over-strictness.
// Usage: pnpm exec tsx binary/test/tools/cre-parity-compare.ts <corpus-dir> <rust-report.json>
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { creParser } from "../../src/cre/index";

interface RustEntry {
    readonly verdict: "identical" | "differs" | "refused" | "unencodable";
    readonly sha256?: string;
}

const [corpusDir, reportPath] = process.argv.slice(2);
if (corpusDir === undefined || reportPath === undefined) {
    throw new Error("usage: cre-parity-compare.ts <corpus-dir> <rust-report.json>");
}
const report = JSON.parse(fs.readFileSync(reportPath, "utf8")) as Record<string, RustEntry>;

/** Header fields of the five counted sections (offset, count), read straight from the bytes. */
const SECTIONS = [
    [0x2a0, 0x2a4],
    [0x2a8, 0x2ac],
    [0x2b0, 0x2b4],
    [0x2c4, 0x2c8],
    [0x2bc, 0x2c0],
] as const;

/** Whether a section with no records stores an offset past the end of the file: the named one-sided class. */
function emptySectionPastEof(bytes: Uint8Array): boolean {
    if (bytes.length < 0x2d4) return false;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    return SECTIONS.some(
        ([offset, count]) => view.getUint32(count, true) === 0 && view.getUint32(offset, true) > bytes.length,
    );
}

const sha256 = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");
const failures: string[] = [];
const namedClass: string[] = [];
let judged = 0;

for (const source of fs.readdirSync(corpusDir).sort()) {
    const totals = { files: 0, identical: 0, nonIdentity: 0, bothRefused: 0, namedOneSided: 0, oneSided: 0, differ: 0 };
    for (const file of fs.readdirSync(path.join(corpusDir, source)).sort()) {
        const key = `${source}/${file}`;
        const input = new Uint8Array(fs.readFileSync(path.join(corpusDir, source, file)));
        const rust = report[key];
        if (rust === undefined) {
            failures.push(`${key}: missing from the Rust report`);
            continue;
        }
        totals.files++;
        const parsed = creParser.parse(input);
        const tsOutput = parsed.errors?.length ? undefined : creParser.serialize(parsed);
        const rustProduced = rust.verdict === "identical" || rust.verdict === "differs";
        if (tsOutput === undefined && !rustProduced) {
            totals.bothRefused++;
            continue;
        }
        if (tsOutput === undefined && rustProduced && emptySectionPastEof(input)) {
            totals.namedOneSided++;
            namedClass.push(key);
            continue;
        }
        if (tsOutput === undefined || !rustProduced) {
            totals.oneSided++;
            failures.push(`${key}: ${tsOutput === undefined ? "TypeScript" : "Rust"} refused, the other did not`);
            continue;
        }
        judged++;
        if (sha256(tsOutput) !== rust.sha256) {
            totals.differ++;
            failures.push(`${key}: Rust and TypeScript outputs differ`);
        }
        if (sha256(tsOutput) === sha256(input)) totals.identical++;
        else totals.nonIdentity++;
    }
    console.log(`${source}: ${JSON.stringify(totals)}`);
}

const control = report["control/bad-signature.cre"];
if (control?.verdict !== "refused") failures.push("control/bad-signature.cre: Rust did not refuse the control");
console.log(`${judged} files judged on both sides; named one-sided class: ${namedClass.join(", ") || "none"}`);
if (failures.length > 0) {
    console.error(failures.slice(0, 50).join("\n"));
    if (failures.length > 50) console.error(`... and ${failures.length - 50} more`);
    process.exitCode = 1;
}
