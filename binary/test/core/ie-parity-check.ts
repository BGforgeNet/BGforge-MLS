/** Core-only corpus checks shared by the repository/external and install tiers. */
import path from "node:path";
import type { Core, Diagnostic } from "../../src/core/index";
export const CORE_MODULE = path.resolve(import.meta.dirname, "../../wasm/formats-ie.wasm");
export interface InvariantTally {
    files: number;
    opened: number;
    refused: number;
    gracefulRead: number;
    writesCompared: number;
    flagged: number;
    allowlisted: number;
    readonly diagnostics: Map<string, number>;
    readonly failures: string[];
}
export function emptyTally(): InvariantTally {
    return {
        files: 0,
        opened: 0,
        refused: 0,
        gracefulRead: 0,
        writesCompared: 0,
        flagged: 0,
        allowlisted: 0,
        diagnostics: new Map(),
        failures: [],
    };
}
export function formatTally(format: string, source: string, t: InvariantTally): string {
    return (
        `${format} invariants, ${source}: ${t.files} files, ${t.opened} opened, ${t.refused} refused, ${t.gracefulRead} graceful reads\n` +
        `  stable writes ${t.writesCompared}; validator flagged files ${t.flagged}; allowlisted ${t.allowlisted}\n` +
        `  diagnostics: ${JSON.stringify([...t.diagnostics].sort())}; failures ${t.failures.length}`
    );
}
export function createIeInvariants(core: Core, format: string) {
    return {
        check(
            label: string,
            bytes: Uint8Array,
            tally: InvariantTally,
            allowlist: ReadonlyMap<string, string>,
            expectedRefusal = false,
        ): void {
            tally.files++;
            const opened = core.open(bytes, format);
            if (!opened.ok) {
                tally.refused++;
                if (!expectedRefusal)
                    tally.failures.push(`${label}: refused: ${opened.diagnostics.map((d) => d.message).join("; ")}`);
                return;
            }
            tally.opened++;
            if (expectedRefusal) tally.failures.push(`${label}: accepted a resource with the wrong format signature`);
            const doc = opened.value;
            try {
                const unreadable = doc.layout().sections.some((s) => s.state === "unreadable");
                if (unreadable) tally.gracefulRead++;
                const findings = doc.validate();
                if (findings.length) tally.flagged++;
                for (const d of findings) {
                    const key = `${d.severity}:${d.code}`;
                    tally.diagnostics.set(key, (tally.diagnostics.get(key) ?? 0) + 1);
                }
                const errors = findings.filter((d) => d.severity === "error");
                if (errors.length && allowlist.has(label)) tally.allowlisted++;
                else for (const d of errors) tally.failures.push(`${label}: validate: ${d.code} (${d.message})`);
                const written = doc.write();
                if (!written.ok) {
                    // A graceful read cannot discard an unreadable section on save.
                    if (!unreadable || !written.diagnostics.some((d: Diagnostic) => d.severity === "error")) {
                        tally.failures.push(`${label}: unexpected write refusal`);
                    }
                    return;
                }
                const again = core.open(written.value, format);
                if (!again.ok) {
                    tally.failures.push(`${label}: cannot reopen written bytes`);
                    return;
                }
                try {
                    const second = again.value.write();
                    if (
                        !second.ok ||
                        second.value.length !== written.value.length ||
                        second.value.some((v, i) => v !== written.value[i])
                    ) {
                        tally.failures.push(`${label}: unchanged write is not stable`);
                    } else tally.writesCompared++;
                } finally {
                    again.value.free();
                }
            } finally {
                doc.free();
            }
        },
    };
}
export type IeInvariants = ReturnType<typeof createIeInvariants>;
