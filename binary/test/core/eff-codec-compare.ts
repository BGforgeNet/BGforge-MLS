/** Temporary two-codec oracle, retained until the EFF cutover captures its goldens. */
import type { Core, Value } from "../../src/core/index";
import { effParser } from "../../src/eff/typescript-codec";
import { getEffCanonicalDocument } from "../../src/eff/canonical-reader";
import { effHeaderSpec } from "../../src/eff/specs/header";
import { effBodySpecAnnotated } from "../../src/eff/specs/body.overrides";
import { codecByteLength } from "../../src/spec/codec-meta";
import { flagArrayToInt } from "../../src/spec/coded-projection";
import { isArraySpec, isCharsSpec, type FieldSpec } from "../../src/spec/types";

export function expectedValue(spec: FieldSpec, value: unknown): Value {
    if (isCharsSpec(spec)) {
        if (typeof value !== "string") throw new Error("Expected string");
        return { kind: "chars", bytes: Array.from(value.split("\0")[0]!, (c) => c.codePointAt(0)!) };
    }
    if (isArraySpec(spec)) {
        if (!Array.isArray(value) || !value.every((n): n is number => typeof n === "number"))
            throw new Error("Expected integer array");
        return { kind: "ints", values: value };
    }
    if (spec.flags) {
        if (!Array.isArray(value) || !value.every((n): n is string => typeof n === "string"))
            throw new Error("Expected flags");
        return { kind: "int", value: flagArrayToInt(spec.flags, value, codecByteLength(spec.codec) * 8) };
    }
    if (typeof value !== "number") throw new Error("Expected integer");
    return { kind: "int", value };
}

export function tsEffFields(bytes: Uint8Array) {
    const parsed = effParser.parse(bytes);
    if (parsed.errors?.length) throw new Error(parsed.errors.join("; "));
    const document = getEffCanonicalDocument(parsed);
    if (!document) throw new Error("EFF parse produced no document");
    const rows: Readonly<Record<string, unknown>>[] = [document.header, document.body];
    return [effHeaderSpec, effBodySpecAnnotated].flatMap((spec, section) =>
        Object.entries(spec).map(([name, field]) => ({
            section,
            index: 0,
            name,
            value: expectedValue(field, rows[section]![name]),
        })),
    );
}

export function effParityTally() {
    return {
        files: 0,
        tsOpened: 0,
        coreOpened: 0,
        oneSidedRefusals: 0,
        bothRefused: 0,
        coreOnly: [] as { file: string; diagnostics: readonly unknown[] }[],
        fields: 0,
        writes: 0,
        failures: [] as string[],
    };
}

export function compareEff(
    core: Core,
    label: string,
    bytes: Uint8Array,
    tally: ReturnType<typeof effParityTally>,
): void {
    tally.files++;
    try {
        const parsed = effParser.parse(bytes);
        const tsOpened = !parsed.errors?.length;
        if (tsOpened) tally.tsOpened++;
        const opened = core.open(bytes, "eff");
        if (!opened.ok) {
            if (tsOpened) {
                tally.oneSidedRefusals++;
                tally.failures.push(`${label}: core refused`);
            } else tally.bothRefused++;
            return;
        }
        tally.coreOpened++;
        const doc = opened.value;
        try {
            if (!tsOpened) {
                tally.coreOnly.push({ file: label, diagnostics: doc.openDiagnostics });
                if (!doc.openDiagnostics.length) tally.failures.push(`${label}: silent core-only open`);
                return;
            }
            for (const field of tsEffFields(bytes)) {
                const actual = doc.get(field.section, field.index, field.name);
                tally.fields++;
                if (JSON.stringify(actual) !== JSON.stringify(field.value))
                    tally.failures.push(
                        `${label}: ${field.name}: ${JSON.stringify(actual)} != ${JSON.stringify(field.value)}`,
                    );
            }
            const written = doc.write();
            if (!written.ok) tally.failures.push(`${label}: core write refused`);
            else {
                tally.writes++;
                const expected = effParser.serialize(parsed);
                if (!Buffer.from(written.value).equals(Buffer.from(expected)))
                    tally.failures.push(`${label}: write bytes differ`);
            }
            for (const error of doc.validate().filter((d) => d.severity === "error"))
                tally.failures.push(`${label}: ${error.message}`);
        } finally {
            doc.free();
        }
    } catch (error: unknown) {
        tally.failures.push(`${label}: ${String(error)}`);
    }
}
