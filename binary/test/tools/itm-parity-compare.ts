// Compares the Rust ITM round trip (`fgbin itm roundtrip` report) with the TypeScript parser and serializer over the
// dumped corpus. Fails on any one-sided refusal, any file where the two outputs differ, and a control the two do not
// both refuse. Usage: pnpm exec tsx binary/test/tools/itm-parity-compare.ts <corpus-dir> <rust-report.json>
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { itmParser } from "../../src/itm/index";

interface RustEntry {
    readonly verdict: "identical" | "differs" | "refused" | "unencodable";
    readonly sha256?: string;
}

const [corpusDir, reportPath] = process.argv.slice(2);
if (corpusDir === undefined || reportPath === undefined) {
    throw new Error("usage: itm-parity-compare.ts <corpus-dir> <rust-report.json>");
}
const report = JSON.parse(fs.readFileSync(reportPath, "utf8")) as Record<string, RustEntry>;

const HEADER_SIZE = 0x72;
const ABILITY_SIZE = 0x38;
const EFFECT_SIZE = 0x30;

/** Read straight from the bytes, independent of both decoders: what makes the canonical layout differ. */
function rawFacts(bytes: Uint8Array): { strayAbilitiesOffset: boolean; trailingEffects: boolean } {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const abilitiesAt = view.getUint32(0x64, true);
    const abilityCount = view.getUint16(0x68, true);
    const effectCount = Math.floor((bytes.length - view.getUint32(0x6a, true)) / EFFECT_SIZE);
    let rangesEnd = view.getUint16(0x6e, true) + view.getUint16(0x70, true);
    for (let i = 0; i < abilityCount; i++) {
        const at = abilitiesAt + i * ABILITY_SIZE;
        rangesEnd = Math.max(rangesEnd, view.getUint16(at + 0x20, true) + view.getUint16(at + 0x1e, true));
    }
    return {
        strayAbilitiesOffset: abilityCount === 0 && abilitiesAt !== HEADER_SIZE,
        trailingEffects: effectCount > rangesEnd,
    };
}

const sha256 = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");
const failures: string[] = [];
let judged = 0;

for (const source of fs.readdirSync(corpusDir).sort()) {
    const files = fs.readdirSync(path.join(corpusDir, source)).sort();
    const totals = {
        files: 0,
        identical: 0,
        bothRefused: 0,
        oneSided: 0,
        differ: 0,
        strayOffset: 0,
        otherNonIdentity: 0,
        trailingEffects: 0,
    };
    for (const file of files) {
        const key = `${source}/${file}`;
        const input = new Uint8Array(fs.readFileSync(path.join(corpusDir, source, file)));
        const rust = report[key];
        if (rust === undefined) {
            failures.push(`${key}: missing from the Rust report`);
            continue;
        }
        totals.files++;
        const parsed = itmParser.parse(input);
        const tsOutput = parsed.errors?.length ? undefined : itmParser.serialize?.(parsed);
        const rustProduced = rust.verdict === "identical" || rust.verdict === "differs";
        if (tsOutput === undefined && !rustProduced) {
            totals.bothRefused++;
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
        const facts = rawFacts(input);
        if (facts.trailingEffects) totals.trailingEffects++;
        if (sha256(tsOutput) === sha256(input)) totals.identical++;
        else if (facts.strayAbilitiesOffset) totals.strayOffset++;
        else totals.otherNonIdentity++;
    }
    console.log(`${source}: ${JSON.stringify(totals)}`);
}

const control = report["control/bad-signature.itm"];
if (control?.verdict !== "refused") failures.push("control/bad-signature.itm: Rust did not refuse the control");
console.log(`${judged} files judged on both sides`);
if (failures.length > 0) {
    console.error(failures.join("\n"));
    process.exitCode = 1;
}
