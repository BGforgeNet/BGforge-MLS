/**
 * The dialog reply check and the `bgforge-ignore` comments that silence it, through `compileSource` - the
 * path the language server and, by way of `toSourceOptions`, the CLI take - so positions are the source's.
 *
 * Scripts call the engine functions directly (`gsay_reply`, `giq_option`) rather than through the
 * headers' macros, which is what the check sees either way once the preprocessor has run.
 */

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { Language, Parser } from "web-tree-sitter";
import { compileSource } from "../src/compile.ts";
import type { CompilerProblem } from "../src/problems.ts";
import { REPO_ROOT } from "@bgforge/shared/cli/test/repo-root.ts";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts.ts";

// Counts the analysis's runs, passing each through, so a test can tell it did not run rather than that
// its warnings were dropped afterwards.
const analysis = vi.hoisted(() => ({ runs: 0 }));
vi.mock("../src/dialog-check.ts", async (importOriginal) => {
    const actual = await importOriginal<typeof import("../src/dialog-check.ts")>();
    return {
        ...actual,
        checkDialogReplies: (...args: Parameters<typeof actual.checkDialogReplies>) => {
            analysis.runs++;
            return actual.checkDialogReplies(...args);
        },
    };
});

const WASM_DIR = path.join(REPO_ROOT, "server/out");
const wasmPresent = builtArtifactsPresent([path.join(WASM_DIR, "tree-sitter-ssl.wasm")], "pnpm build:grammar");

/** A talk procedure entering `Node001`, as the engine starts a conversation. */
const TALK = "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n";
const HEAD = "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Node002;\nprocedure Node999;\n";
const TAIL =
    "procedure Node002 begin\n   gsay_reply(0, 200);\n   giq_option(4, 0, 201, Node999, 50);\nend\n" +
    "procedure Node999 begin\nend\nprocedure start begin\nend\n";

/** A script whose `Node001` has `body` as its lines, numbered from line 12. */
function script(body: string): string {
    return `${HEAD}${TALK}procedure Node001 begin\n${body}end\n${TAIL}`;
}
const NODE_FIRST_LINE = 12;

describe.skipIf(!wasmPresent)("dialog reply check", () => {
    let parser: Parser;

    beforeAll(async () => {
        await Parser.init({ wasmBinary: fs.readFileSync(path.join(WASM_DIR, "web-tree-sitter.wasm")) });
        parser = new Parser();
        parser.setLanguage(await Language.load(path.join(WASM_DIR, "tree-sitter-ssl.wasm")));
    });

    /** Compiles `text` as `main.ssl` in a scratch directory holding `files`; returns its warnings. */
    function warnings(text: string, files: Record<string, string> = {}): CompilerProblem[] {
        const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ssl-dlg-"));
        try {
            for (const [name, body] of Object.entries(files)) fs.writeFileSync(path.join(dir, name), body);
            const result = compileSource(parser, text, path.join(dir, "main.ssl"));
            expect(result.problems).toEqual([]);
            return result.warnings.map((w) => (w.file ? { ...w, file: path.basename(w.file) } : w));
        } finally {
            fs.rmSync(dir, { recursive: true, force: true });
        }
    }

    /** `[line, check]` of each finding, the line numbered within `Node001`'s body from 0. */
    function findings(body: string): Array<[number, string]> {
        return warnings(script(body)).map((w) => [
            w.line - NODE_FIRST_LINE,
            /\[([a-z-]+)\]$/.exec(w.message)?.[1] ?? w.message,
        ]);
    }

    it("finds an option on a branch that sets no reply, at the option's line", () => {
        // The Happy Harry crash (Restoration Project #424): the inner `else` adds an option and no reply.
        const body =
            "   if (local_var(0) == 1) then begin\n" +
            "      if (local_var(1) == 1) then begin\n" +
            "         gsay_reply(0, 141);\n" +
            "         giq_option(4, 0, 132, Node002, 50);\n" +
            "      end else\n" +
            "         giq_option(4, 0, 129, Node002, 50);\n" +
            "   end else begin\n" +
            "      gsay_reply(0, 102);\n" +
            "   end\n" +
            "   giq_option(4, 0, 103, Node999, 50);\n";
        expect(findings(body)).toEqual([[5, "no-reply"]]);
    });

    it("passes the same node once the branch sets its reply", () => {
        const body =
            "   if (local_var(0) == 1) then begin\n" +
            "      gsay_reply(0, 102);\n" +
            "      giq_option(4, 0, 129, Node002, 50);\n" +
            "   end else begin\n" +
            "      gsay_reply(0, 102);\n" +
            "   end\n" +
            "   giq_option(4, 0, 103, Node999, 50);\n";
        expect(findings(body)).toEqual([]);
    });

    it("finds an option a later reply clears, and only that", () => {
        const body =
            "   if (local_var(0) == 1) then\n" +
            "      giq_option(4, 0, 200, Node002, 50);\n" +
            "   gsay_reply(0, 142);\n" +
            "   giq_option(4, 0, 143, Node999, 50);\n";
        expect(findings(body)).toEqual([[1, "lost-option"]]);
    });

    it("does not take a reply in a sibling branch for one that follows the option", () => {
        const body =
            "   if (local_var(0) == 1) then begin\n" +
            "      gsay_reply(0, 141);\n" +
            "      giq_option(4, 0, 132, Node002, 50);\n" +
            "   end else\n" +
            "      gsay_reply(0, 102);\n" +
            "   giq_option(4, 0, 103, Node999, 50);\n";
        expect(findings(body)).toEqual([]);
    });

    it("takes an else-if chain whose every arm replies as exhaustive", () => {
        const body =
            "   if (local_var(0) == 4) then\n" +
            "      gsay_reply(0, 304);\n" +
            "   else if (local_var(0) == 5) then\n" +
            "      gsay_reply(0, 309);\n" +
            "   giq_option(4, 0, 311, Node999, 50);\n";
        expect(findings(body)).toEqual([]);
    });

    it("does not take a lone if as exhaustive", () => {
        const body =
            "   if (local_var(0) == 4) then\n      gsay_reply(0, 304);\n   giq_option(4, 0, 311, Node999, 50);\n";
        expect(findings(body)).toEqual([[2, "no-reply"]]);
    });

    it("reports one finding per path, not every option after the first", () => {
        const body = "   giq_option(4, 0, 1, Node999, 50);\n   giq_option(4, 0, 2, Node999, 50);\n";
        expect(findings(body)).toEqual([[0, "no-reply"]]);
    });

    it("counts a reply set by a called procedure", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Greet;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Greet begin\n   gsay_reply(0, 100);\nend\n" +
            "procedure Node001 begin\n   call Greet;\n   giq_option(4, 0, 101, Node999, 50);\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text)).toEqual([]);
    });

    it("checks a procedure called after a reply as replied", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Options;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Options begin\n   giq_option(4, 0, 101, Node999, 50);\nend\n" +
            "procedure Node001 begin\n   gsay_reply(0, 100);\n   call Options;\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text)).toEqual([]);
    });

    it("lets a barter node offer options under the reply that led to it", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Barter;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Barter begin\n   gdialog_mod_barter(0);\n   giq_option(4, 0, 101, Node001, 50);\nend\n" +
            "procedure Node001 begin\n   gsay_reply(0, 100);\n   giq_option(4, 0, 102, Barter, 50);\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text)).toEqual([]);
    });

    it("lets a node only options reach, with no reply of its own, continue the previous one", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure More;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure More begin\n   giq_option(4, 0, 101, Node999, 50);\nend\n" +
            "procedure Node001 begin\n   gsay_reply(0, 100);\n   giq_option(4, 0, 102, More, 50);\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text)).toEqual([]);
    });

    it("still finds a node with no reply that a conversation starts in", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Node001 begin\n   giq_option(4, 0, 101, Node999, 50);\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text).map((w) => [w.line, w.message.endsWith("[no-reply]")])).toEqual([[11, true]]);
    });

    it("places a finding written through a macro at the macro's line", () => {
        const text = "#define NOption(x, y, z) giq_option(z, 0, x, y, 50)\n" + script("   NOption(129, Node002, 4);\n");
        expect(warnings(text).map((w) => w.line)).toEqual([NODE_FIRST_LINE + 1]);
    });

    it("is not run under -n", () => {
        const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ssl-dlg-"));
        try {
            const text = script("   giq_option(4, 0, 1, Node999, 50);\n");
            const entry = path.join(dir, "main.ssl");
            analysis.runs = 0;
            compileSource(parser, text, entry, { noWarnings: true });
            expect(analysis.runs).toBe(0);
            compileSource(parser, text, entry);
            expect(analysis.runs).toBe(1);
        } finally {
            fs.rmSync(dir, { recursive: true, force: true });
        }
    });

    it("finds an option added with gsay_option", () => {
        expect(findings("   gsay_option(0, 1, Node999, 50);\n")).toEqual([[0, "no-reply"]]);
    });

    it("takes gsay_message as clearing the reply", () => {
        const body = "   gsay_reply(0, 1);\n   gsay_message(0, 2, 50);\n   giq_option(4, 0, 3, Node999, 50);\n";
        expect(findings(body)).toEqual([[2, "no-reply"]]);
    });

    it("follows a return out of one path and checks the rest", () => {
        const body =
            "   if (local_var(0) == 1) then begin\n" +
            "      gsay_reply(0, 1);\n" +
            "      giq_option(4, 0, 2, Node999, 50);\n" +
            "      return;\n" +
            "   end\n" +
            "   giq_option(4, 0, 3, Node999, 50);\n";
        expect(findings(body)).toEqual([[5, "no-reply"]]);
    });

    it("counts a reply set by a procedure called inside an expression", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Greet;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Greet begin\n   gsay_reply(0, 100);\n   return 1;\nend\n" +
            "procedure Node001 begin\n   variable x;\n   x := Greet;\n   giq_option(4, 0, 101, Node999, 50);\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text)).toEqual([]);
    });

    it("settles through mutual recursion", () => {
        const text =
            "procedure start;\nprocedure talk_p_proc;\nprocedure Node001;\nprocedure Node002;\nprocedure Node999;\n" +
            "procedure talk_p_proc begin\n   gsay_start;\n   call Node001;\n   gsay_end;\nend\n" +
            "procedure Node001 begin\n   if (local_var(0)) then call Node002;\n   giq_option(4, 0, 1, Node999, 50);\nend\n" +
            "procedure Node002 begin\n   gsay_reply(0, 2);\n   if (local_var(1)) then call Node001;\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text).map((w) => [w.line, w.message.endsWith("[no-reply]")])).toEqual([[13, true]]);
    });

    it("carries the missing reply down a long call chain", () => {
        // Declared against call order, so the state moves one procedure per round.
        const depth = 150;
        const names = Array.from({ length: depth }, (_, i) => `P${i}`);
        const bodies = names
            .map((name, i) =>
                i === depth - 1
                    ? `procedure ${name} begin\n   giq_option(4, 0, 1, Node999, 50);\nend\n`
                    : `procedure ${name} begin\n   call P${i + 1};\nend\n`,
            )
            .toReversed()
            .join("");
        const text =
            `procedure start;\nprocedure talk_p_proc;\nprocedure Node999;\n${names.map((n) => `procedure ${n};\n`).join("")}` +
            bodies +
            "procedure talk_p_proc begin\n   gsay_start;\n   call P0;\n   gsay_end;\nend\n" +
            "procedure Node999 begin\nend\nprocedure start begin\nend\n";
        expect(warnings(text).map((w) => w.message.endsWith("[no-reply]"))).toEqual([true]);
    });

    it("reports at the source line past a backslash-continued #define and with CRLF line ends", () => {
        const text = `#define M 4, \\\n 0\n${script("   giq_option(M, 1, Node999, 50);\n")}`.replaceAll("\n", "\r\n");
        expect(warnings(text).map((w) => w.line)).toEqual([NODE_FIRST_LINE + 2]);
    });

    describe("bgforge-ignore", () => {
        const OPTION = "   giq_option(4, 0, 1, Node999, 50);";

        /** Messages and lines of the warnings for `Node001`'s `body`, lines numbered within the body from 0. */
        function report(body: string): Array<[number, string]> {
            return warnings(script(body)).map((w) => [w.line - NODE_FIRST_LINE, w.message]);
        }

        it("silences the finding on its own line when it follows code", () => {
            expect(report(`${OPTION} // bgforge-ignore no-reply reply set by the caller\n`)).toEqual([]);
        });

        it("silences the next line when it stands alone", () => {
            expect(report(`   // bgforge-ignore no-reply reply set by the caller\n${OPTION}\n`)).toEqual([]);
        });

        it("applies a block comment before code to that line", () => {
            expect(report(`   /* bgforge-ignore no-reply reason */ ${OPTION.trim()}\n`)).toEqual([]);
        });

        it("applies a block comment spanning lines to the line after it ends", () => {
            expect(report(`   /* bgforge-ignore no-reply\n      reply set by the caller */\n${OPTION}\n`)).toEqual([]);
        });

        it("is not read from inside a string", () => {
            const body = `   display_msg("// bgforge-ignore no-reply reason");\n${OPTION}\n`;
            expect(report(body).map(([line, m]) => [line, m.endsWith("[no-reply]")])).toEqual([[1, true]]);
        });

        it("takes the reason after an optional --, and a block comment", () => {
            expect(report(`${OPTION} /* bgforge-ignore no-reply -- reply set by the caller */\n`)).toEqual([]);
        });

        it("takes a comma-joined list of checks", () => {
            const body =
                "   if (local_var(0) == 1) then\n" +
                "      giq_option(4, 0, 200, Node002, 50); // bgforge-ignore lost-option,no-reply kept on purpose\n" +
                "   gsay_reply(0, 142);\n";
            expect(report(body)).toEqual([
                [1, `bgforge-ignore: no 'no-reply' finding on line ${NODE_FIRST_LINE + 1} to silence`],
            ]);
        });

        it("silences only the check it names", () => {
            expect(report(`${OPTION} // bgforge-ignore lost-option reason\n`).map(([, m]) => m)).toEqual([
                expect.stringMatching(/\[no-reply\]$/),
                `bgforge-ignore: no 'lost-option' finding on line ${NODE_FIRST_LINE} to silence`,
            ]);
        });

        it("does not reach past the next line", () => {
            const lines = report(`   // bgforge-ignore no-reply reason\n\n${OPTION}\n`).map(([line]) => line);
            expect(lines).toEqual([2, 0]);
        });

        it("reports a directive with no check name", () => {
            expect(report(`${OPTION} // bgforge-ignore\n`).map(([, m]) => m)).toContain(
                "bgforge-ignore needs a check name and a reason",
            );
        });

        it("reports a missing reason, and still silences", () => {
            expect(report(`${OPTION} // bgforge-ignore no-reply\n`)).toEqual([
                [0, "bgforge-ignore needs a reason after the check name"],
            ]);
            expect(report(`${OPTION} // bgforge-ignore no-reply --\n`)).toEqual([
                [0, "bgforge-ignore needs a reason after the check name"],
            ]);
        });

        it("reports an unknown check", () => {
            expect(report(`${OPTION} // bgforge-ignore no-replies reason\n`).map(([, m]) => m)).toContain(
                "bgforge-ignore: unknown check 'no-replies'",
            );
        });

        it("reads a space after a comma as the start of the reason", () => {
            const messages = report(`${OPTION} // bgforge-ignore no-reply, lost-option reason\n`).map(([, m]) => m);
            expect(messages).toContain("bgforge-ignore: unknown check ''");
        });

        it("is not a directive unless it starts the comment", () => {
            expect(report(`${OPTION} // see bgforge-ignore no-reply reason\n`).map(([, m]) => m)).toEqual([
                expect.stringMatching(/\[no-reply\]$/),
            ]);
        });

        it("silences a finding in a header from the header, without calling it unused elsewhere", () => {
            const header =
                "procedure Shared begin\n" +
                "   giq_option(4, 0, 1, Node999, 50); // bgforge-ignore no-reply shared menu\n" +
                "   giq_option(4, 0, 2, Node999, 50); // bgforge-ignore lost-option never lost\n" +
                "end\n";
            const text =
                "procedure start;\nprocedure talk_p_proc;\nprocedure Shared;\nprocedure Node999;\n" +
                '#include "shared.h"\n' +
                "procedure talk_p_proc begin\n   gsay_start;\n   call Shared;\n   gsay_end;\nend\n" +
                "procedure Node999 begin\nend\nprocedure start begin\nend\n";
            expect(warnings(text, { "shared.h": header })).toEqual([]);
        });

        it("reports a malformed directive in a header against the header", () => {
            const header =
                "procedure Shared begin\n   giq_option(4, 0, 1, Node999, 50); // bgforge-ignore nope reason\nend\n";
            const text =
                "procedure start;\nprocedure talk_p_proc;\nprocedure Shared;\nprocedure Node999;\n" +
                '#include "shared.h"\n' +
                "procedure talk_p_proc begin\n   gsay_start;\n   call Shared;\n   gsay_end;\nend\n" +
                "procedure Node999 begin\nend\nprocedure start begin\nend\n";
            expect(warnings(text, { "shared.h": header })).toContainEqual(
                expect.objectContaining({ file: "shared.h", line: 2, message: "bgforge-ignore: unknown check 'nope'" }),
            );
        });

        it("reports a header's malformed directive once when the header is read twice", () => {
            const text = '#include "defs.h"\n#include "defs.h"\nprocedure start;\nprocedure start begin\nend\n';
            expect(warnings(text, { "defs.h": "// bgforge-ignore nope reason\n#define X 1\n" })).toEqual([
                { file: "defs.h", line: 1, column: 1, message: "bgforge-ignore: unknown check 'nope'" },
            ]);
        });

        it("ignores a directive in a branch the preprocessor skips", () => {
            const body = `#if 0\n   // bgforge-ignore no-reply reason\n#endif\n${OPTION}\n`;
            expect(report(body).map(([line, m]) => [line, /\[([a-z-]+)\]$/.exec(m)?.[1]])).toEqual([[3, "no-reply"]]);
        });

        it("places a multi-line directive past a backslash-continued line at its source lines", () => {
            const splice = "#define M 4, \\\n 0\n";
            const directive = "   /* bgforge-ignore no-reply\n      reason */\n";
            expect(warnings(splice + script(`${directive}   giq_option(M, 1, Node999, 50);\n`))).toEqual([]);
            // The spliced `#define` moves the node down by two lines; the directive spans body lines 0 and 1.
            expect(warnings(splice + script(`${directive}   display_msg("x");\n`)).map((w) => w.message)).toEqual([
                `bgforge-ignore: no 'no-reply' finding on line ${NODE_FIRST_LINE + 4} to silence`,
            ]);
        });

        it("reads a directive on a line a multi-line macro call spans", () => {
            const text =
                "#define NOption(x, y, z) giq_option(z, 0, x, y, 50)\n" +
                script("   NOption(1,\n      Node999, 4); // bgforge-ignore no-reply reason\n");
            // The call is reported on its first line, so a directive on its last line is not for it. The
            // `#define` line moves the node down by one.
            expect(warnings(text).map((w) => [w.line, w.message])).toEqual([
                [NODE_FIRST_LINE + 1, expect.stringMatching(/\[no-reply\]$/)],
                [
                    NODE_FIRST_LINE + 2,
                    `bgforge-ignore: no 'no-reply' finding on line ${NODE_FIRST_LINE + 2} to silence`,
                ],
            ]);
        });
    });
});
