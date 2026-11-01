// Compares the Rust ITM validator (`fgbin itm validate` report) with the TypeScript strict canonical schema over the
// dumped corpus. Prints, per source, the Rust structural errors (expected none on shipped files), the value findings
// both sides report at the same path, the ones only one side reports, and the TypeScript-only derived-field class
// (the Rust encoder recomputes those fields, so its validator has no such check). Fails on a value finding only one
// side reports, or a Rust structural error on a shipped file.
// Usage: pnpm exec tsx binary/test/tools/itm-validate-compare.ts <corpus-dir> <rust-validate-report.json>
import fs from "node:fs";
import path from "node:path";
import { getItmCanonicalDocument } from "../../src/itm/canonical-reader";
import { itmCanonicalDocumentSchema } from "../../src/itm/canonical-schemas";
import { itmParser } from "../../src/itm/index";

interface RustFinding {
    readonly severity: "error" | "warning";
    readonly code: string;
    readonly path: string | null;
}
type RustEntry = { readonly refused: string } | { readonly findings: readonly RustFinding[] };

const [corpusDir, reportPath] = process.argv.slice(2);
if (corpusDir === undefined || reportPath === undefined) {
    throw new Error("usage: itm-validate-compare.ts <corpus-dir> <rust-validate-report.json>");
}
const report = JSON.parse(fs.readFileSync(reportPath, "utf8")) as Record<string, RustEntry>;

/** `["abilities", 1, "target"]` as the Rust path reads: `abilities[1].target`. */
function renderPath(segments: readonly PropertyKey[]): string {
    return segments
        .map((segment, i) =>
            typeof segment === "number" ? `[${segment}]` : i === 0 ? String(segment) : `.${String(segment)}`,
        )
        .join("");
}

const failures: string[] = [];
const valueCodes = new Map<string, number>();
for (const source of fs.readdirSync(corpusDir).sort()) {
    const totals = { files: 0, rustErrors: 0, valueBoth: 0, valueRustOnly: 0, valueTsOnly: 0, tsDerived: 0 };
    for (const file of fs.readdirSync(path.join(corpusDir, source)).sort()) {
        const key = `${source}/${file}`;
        const rust = report[key];
        if (rust === undefined) {
            failures.push(`${key}: missing from the Rust report`);
            continue;
        }
        totals.files++;
        const parsed = itmParser.parse(new Uint8Array(fs.readFileSync(path.join(corpusDir, source, file))));
        const doc = parsed.errors?.length ? undefined : getItmCanonicalDocument(parsed);
        if ("refused" in rust || doc === undefined) {
            if (!("refused" in rust && doc === undefined)) failures.push(`${key}: only one side could read the file`);
            continue;
        }
        const rustErrors = rust.findings.filter((f) => f.severity === "error");
        totals.rustErrors += rustErrors.length;
        if (source !== "control" && rustErrors.length > 0) {
            failures.push(`${key}: Rust structural errors ${rustErrors.map((f) => f.code).join(", ")}`);
        }
        const rustValues = new Set(rust.findings.filter((f) => f.severity === "warning").map((f) => String(f.path)));
        for (const f of rust.findings) {
            if (f.severity === "warning") valueCodes.set(f.code, (valueCodes.get(f.code) ?? 0) + 1);
        }
        const tsValues = new Set<string>();
        const result = itmCanonicalDocumentSchema.safeParse(doc);
        for (const issue of result.success ? [] : result.error.issues) {
            if (issue.message.startsWith("derived field")) totals.tsDerived++;
            else tsValues.add(renderPath(issue.path));
        }
        for (const p of rustValues) {
            if (tsValues.has(p)) totals.valueBoth++;
            else {
                totals.valueRustOnly++;
                failures.push(`${key}: ${p} flagged by Rust only`);
            }
        }
        for (const p of tsValues) {
            if (!rustValues.has(p)) {
                totals.valueTsOnly++;
                failures.push(`${key}: ${p} flagged by TypeScript only`);
            }
        }
    }
    console.log(`${source}: ${JSON.stringify(totals)}`);
}
console.log(`Rust value findings by code: ${JSON.stringify(Object.fromEntries(valueCodes))}`);
if (failures.length > 0) {
    console.error(failures.slice(0, 50).join("\n"));
    if (failures.length > 50) console.error(`... and ${failures.length - 50} more`);
    process.exitCode = 1;
}
