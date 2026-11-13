/** Snapshot values at the core boundary; byte layout and encoding stay in Rust. */
import type { Outcome } from "../core/wasm";
import type { Value } from "../core/boundary";
import { codecByteLength } from "../spec/codec-meta";
import { flagArrayToInt } from "../spec/coded-projection";
import { isArraySpec, isCharsSpec, type FieldSpec } from "../spec/types";

export function coreValue<T>(outcome: Outcome<T>): T {
    if (!outcome.ok) throw new Error(outcome.diagnostics.map((d) => d.message).join("; "));
    return outcome.value;
}

export function fieldValue(spec: FieldSpec, value: unknown, label: string): Value {
    if (isCharsSpec(spec)) {
        if (typeof value !== "string") throw new Error("Expected text");
        const bytes = Array.from(value, (c) => c.codePointAt(0)!);
        if (bytes.some((b) => b > 255)) throw new Error(`${label} strings contain only byte-valued characters`);
        return { kind: "chars", bytes };
    }
    if (isArraySpec(spec)) {
        if (!Array.isArray(value) || !value.every((v): v is number => typeof v === "number"))
            throw new Error("Expected integer array");
        return { kind: "ints", values: value };
    }
    if (spec.flags) {
        if (!Array.isArray(value) || !value.every((v): v is string => typeof v === "string"))
            throw new Error("Expected flag names");
        return { kind: "int", value: flagArrayToInt(spec.flags, value, codecByteLength(spec.codec) * 8) };
    }
    if (typeof value !== "number") throw new Error("Expected integer");
    return { kind: "int", value };
}
