import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import { td as transpile } from "../../../transpilers/test/frozen-reference";
import { TranspileError } from "../../../transpilers/common/transpile-error";
import type { PrepareRequest, Span } from "../../../transpilers/test/oracle/differential";
interface Diagnostic {
    message: string;
    file: string;
    span: Span;
    unmapped?: boolean;
}
type Result =
    | {
          status: "success";
          artifacts: { bytes: number[] }[];
          warnings: Diagnostic[];
          provenance: { source: { file: string; span: Span } | null }[];
      }
    | { status: "refused"; diagnostics: Diagnostic[] };
const cases = [
    { name: "quoted state method labels", source: 'begin("DLG", {"quoted"(){say(tra(1));}});' },
    {
        name: "wide replacement state numbers",
        source: 'replace("DLG", {2147483648:function wide(){say(tra(1));}, 1e30:function large(){say(tra(2));}, 0x10:function hex(){say(tra(3));}});',
    },
    { name: "quoted replacement key refusal", source: 'replace("DLG", {"1e30":function large(){say(tra(2));}});' },
    { name: "quoted patch field refusal", source: 'alterTrans("DLG", [0], [0], {"trigger": False()});' },
    { name: "anonymous legacy chain", source: 'chain(function () {say("SPEAKER", tra(1)); exit();});' },
    { name: "nested state arrays", source: 'function s(){say(tra(1));} begin("DLG", [[[s]]]);' },
    { name: "state list spread", source: 'function s(){say(tra(1));} const states=[s]; begin("DLG", [...states]);' },
    { name: "member construct refusal", source: 'function s(){say(tra(1));} fake.begin("DLG", [s]);' },
    { name: "member statement refusal", source: 'function s(){fake.say(tra(1));} begin("DLG", [s]);' },
    { name: "member chain statement refusal", source: 'chain("DLG", "s", () => {fake.say(tra(1));});' },
    {
        name: "dead name collision",
        source: 'import { shared } from "./lib";\nfunction start() {say("local"); exit();}\nbegin("DLG", [shared,start]);',
        lib: 'function start() {say("dead");}\nexport function shared() {say("imported");exit();}',
    },
    {
        name: "UTF-16 and CRLF",
        source: 'const marker = "\u{1F600}"; function orphan() {}\r\nfunction start() { say("\u{1F600}"); exit(); }\r\nappend("DLG", [start]);\r\n',
    },
    {
        name: "literal spelling",
        source: 'function start() { action(Foo(0x10, 0b11, -0)); exit(); } begin("DLG", [start]);',
    },
    { name: "literal tilde refusal", source: 'function start() {say("a~b");} begin("DLG", [start]);' },
    { name: "mapped action tilde refusal", source: '\nfunction start() {action(Foo("a~b"));} begin("DLG", [start]);' },
    { name: "unmapped patch tilde refusal", source: 'replaceSay("DLG", 0, "a~b");' },
    {
        name: "imported state collision",
        source: 'import { start as shared } from "./lib";\nfunction start() {say("local"); exit();}\nbegin("DLG", [shared,start]);',
        lib: 'export function start() {say("imported");exit();}',
    },
    {
        name: "dead imported state",
        source: 'import { shared } from "./lib";\nfunction orphan() {say("orphan");}\nbegin("DLG", [shared]);',
        lib: 'export function shared() {say("shared");exit();}\nfunction dead() {say("dead");}',
    },
    {
        name: "imported error",
        source: 'import { shared } from "./lib";\nbegin("DLG", [shared]);',
        lib: "export function shared() {\n  reply(42);\n}",
    },
    { name: "default named export", source: 'const item = begin("DLG", []); export {item as default};' },
    {
        name: "copy and gendered text",
        source: 'function start(){say({male:tra(1),female:tlk(2),maleSound:"SOUND"});reply("done").copyTransLate("OTHER",0,{safe:true});}appendEarly("DLG",[start],{ifFileExists:true});',
    },
];
function shape(result: Result): unknown {
    if (result.status === "refused") {
        const d = result.diagnostics[0];
        return {
            status: result.status,
            message: d?.message,
            location: { file: d?.file, ...(d?.unmapped ? {} : { line: (d?.span.start.line ?? -1) + 1 }) },
        };
    }
    return {
        status: result.status,
        output: Buffer.from(result.artifacts[0]?.bytes ?? []).toString("utf8"),
        warnings: result.warnings.map((w) => ({
            message: w.message,
            line: w.span.start.line + 1,
            columnStart: w.span.start.column,
            columnEnd: w.span.end.column,
        })),
        sourceMap: result.provenance.map((p) =>
            p.source ? { file: p.source.file, line: p.source.span.start.line } : null,
        ),
    };
}
describe("TD source fidelity beyond the frozen corpus", () => {
    it.each(cases)("matches $name", async (item) => {
        const directory = fs.mkdtempSync(path.join(REPO_ROOT, "tmp/S3-td-extra-"));
        try {
            const entry = path.join(directory, "main.td");
            const lib = path.join(directory, "lib.ts");
            fs.writeFileSync(entry, item.source);
            if (item.lib) fs.writeFileSync(lib, item.lib);
            const input: PrepareRequest = {
                entry: { id: entry, text: item.source, revision: "buffer" },
                modules: item.lib ? [{ id: lib, text: item.lib, revision: "1" }] : [],
                resolutions: item.lib ? [{ importer: entry, specifier: "./lib", target: lib }] : [],
                translation: { policy: "source" },
            };
            let expected: unknown;
            try {
                const result = await transpile(entry, item.source);
                expected = {
                    status: "success",
                    output: result.output,
                    warnings: result.warnings,
                    sourceMap: result.sourceMap.map((origin) => origin ?? null),
                };
            } catch (error) {
                if (!(error instanceof TranspileError)) throw error;
                expected = { status: "refused", message: error.message, location: error.location };
            }
            const child = spawnSync(path.join(REPO_ROOT, "target/debug/examples/td"), {
                input: JSON.stringify([input]),
                encoding: "utf8",
                timeout: SPAWN_TIMEOUT_MS,
            });
            if (child.error) throw child.error;
            expect(child.status, child.stderr).toBe(0);
            const result = (JSON.parse(child.stdout) as Result[])[0];
            if (!result) throw new Error("Missing transform result");
            expect(shape(result)).toEqual(expected);
        } finally {
            fs.rmSync(directory, { recursive: true, force: true });
        }
    });
});
