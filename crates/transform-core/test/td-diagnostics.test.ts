import { describe, expect, it, vi } from "vitest";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import type { PrepareRequest, Span } from "../../../transpilers/test/oracle/differential";

vi.mock("../../../server/src/lsp-connection", () => ({ getConnection: () => ({ sendDiagnostics: vi.fn() }) }));
const { setDiagnostics, getDiagnostics, clearAllDiagnostics } = await import("../../../server/src/diagnostic-store");
const { relocateGeneratedDiagnostics } = await import("../../../server/src/core/generated-diagnostics");
interface Success {
    status: "success";
    artifacts: { bytes: number[] }[];
    provenance: { source: { file: string; span: Span } | null }[];
}
interface Refused {
    status: "refused";
    diagnostics: { message: string; file: string; span: Span; unmapped?: boolean }[];
}
function transform(source: string, imported: string): Success | Refused {
    const input: PrepareRequest = {
        entry: { id: "/mod/main.td", revision: "buffer", text: source },
        modules: [
            { id: "/mod/lib.ts", revision: "1", text: imported },
            { id: "/mod/main.td", revision: "disk", text: "const = ;" },
        ],
        resolutions: [{ importer: "/mod/main.td", specifier: "./lib", target: "/mod/lib.ts" }],
        translation: { policy: "source" },
    };
    const child = spawnSync(path.join(REPO_ROOT, "target/debug/examples/td"), {
        input: JSON.stringify([input]),
        encoding: "utf8",
        timeout: SPAWN_TIMEOUT_MS,
    });
    if (child.error) throw child.error;
    expect(child.status, child.stderr).toBe(0);
    const results = JSON.parse(child.stdout) as (Success | Refused)[];
    const result = results[0];
    if (!result) throw new Error("Missing transform result");
    return result;
}
function success(result: Success | Refused): Success {
    if (result.status !== "success") throw new Error(JSON.stringify(result));
    return result;
}
function refusal(result: Success | Refused): Refused {
    if (result.status !== "refused") throw new Error(JSON.stringify(result));
    return result;
}
describe("TD compiler diagnostic provenance", () => {
    it("keeps an imported refusal on its original source line", () => {
        const result = refusal(
            transform(
                'import { shared } from "./lib";\nappend("DLG", shared);',
                "export function shared() {\r\n  say(42);\r\n}",
            ),
        );
        expect(result.diagnostics[0]?.file).toBe("/mod/lib.ts");
        expect(result.diagnostics[0]?.span.start.line).toBe(1);
        expect(result.diagnostics[0]?.message).toBe(
            "dialog text is tra(), tlk(), tlkForced() or a string, not an integer",
        );
    });
    it("relocates a mapped D line and retains an unmapped construct on D", () => {
        const result = success(
            transform(
                'import { shared } from "./lib";\nappend("DLG", shared);\nextendTop("DLG", 0, () => {reply(tra(2)).exit();});',
                'export function shared() {\r\n  say("hello");\r\n  exit();\r\n}',
            ),
        );
        const lines = Buffer.from(result.artifacts[0]?.bytes ?? [])
            .toString("utf8")
            .split("\n");
        const mapped = lines.findIndex((line) => line.includes("hello"));
        const unmapped = lines.findIndex((line) => line.includes("EXTEND_TOP"));
        expect(mapped).toBeGreaterThan(0);
        expect(unmapped).toBeGreaterThan(mapped);
        const generated = "file:///mod/main.d";
        const imported = "file:///mod/lib.ts";
        const error = (line: number, message: string) => ({
            message,
            range: { start: { line, character: 3 }, end: { line, character: 9 } },
        });
        try {
            setDiagnostics(generated, "compiler", [error(mapped, "mapped"), error(unmapped, "unmapped")]);
            relocateGeneratedDiagnostics(
                generated,
                result.provenance.map((p) =>
                    p.source ? { file: p.source.file, line: p.source.span.start.line } : undefined,
                ),
            );
            expect(getDiagnostics(imported, "compiler").map((d) => ({ message: d.message, range: d.range }))).toEqual([
                { message: "mapped", range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } } },
            ]);
            expect(getDiagnostics(generated, "compiler").map((d) => d.message)).toEqual(["unmapped"]);
        } finally {
            clearAllDiagnostics(generated);
            clearAllDiagnostics(imported);
        }
    });
});
