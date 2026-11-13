/** Independent read-only assertions for ownership preserved by core operations. */
import type { IeEffectRangeFields } from "../../src/cross-ref-relationship";
export type { IeEffectRangeFields } from "../../src/cross-ref-relationship";

export function createEffectPartition(
    fields: IeEffectRangeFields,
    options: { requireContiguousOrder?: boolean; ownerNoun?: string } = {},
) {
    return {
        validateEffectPartition(doc: {
            header: Record<string, unknown>;
            abilities: readonly Record<string, unknown>[];
            effects: readonly unknown[];
        }): string[] {
            const number = (record: Record<string, unknown>, key: string): number => {
                const value = record[key];
                if (typeof value !== "number") throw new Error(`Missing numeric range field ${key}`);
                return value;
            };
            const ranges = doc.abilities.map(
                (owner) => [number(owner, fields.abilityStart), number(owner, fields.abilityCount)] as const,
            );
            if (fields.headerStart && fields.headerCount)
                ranges.unshift([number(doc.header, fields.headerStart), number(doc.header, fields.headerCount)]);
            const issues: string[] = [];
            const coverage = new Uint32Array(doc.effects.length);
            let expectedStart = 0;
            for (const [start, count] of ranges) {
                if (!Number.isInteger(start) || !Number.isInteger(count) || start < 0 || count < 0)
                    issues.push("Invalid range");
                if (count <= 0) continue;
                if (start + count > coverage.length) issues.push("Range exceeds the record count");
                if (options.requireContiguousOrder !== false && start !== expectedStart)
                    issues.push("Range violates canonical order");
                expectedStart = start + count;
                for (let i = Math.max(0, start); i < Math.min(start + count, coverage.length); i++) coverage[i]!++;
            }
            for (const count of coverage)
                if (count !== 1) issues.push(count === 0 ? "Orphan record" : "Overlapping ranges");
            return issues;
        },
    };
}
