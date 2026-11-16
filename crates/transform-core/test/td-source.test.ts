import { beforeAll, describe, expect, it, vi } from "vitest";
import fs from "node:fs";
import path from "node:path";
import type { DDialogData } from "@bgforge/shared/dialog-types";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { parseTDSource } from "../../../server/src/td/dialog-source";
import { nativeSourceModels, wasmSourceModel } from "./td-source-helpers";

vi.mock("../../../server/src/logger", () => ({ conlog: vi.fn() }));

interface Capture {
    file: string;
    source: string;
    model: DDialogData;
}
const oracle = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
) as { models: Capture[] };
const edges = [
    "function a() { say(tra(1));\nfunction b() { say(tra(2)); }",
    "function a() { say(tra(1)); }\nif (x) { function b() {}",
    "function a( { say(tra(1)); } function b() {}",
    "function a() { reply(tra(1)).goTo(; } function b() {}",
    "function a() {} /* unclosed",
    'function a() {say("unterminated);}',
    "function a() {}\nconst a = 1;",
    "break; return; function a() { exit(); }",
    "export function a() {say(tra(1));exit();} export default function b(){}",
    'declare function a():void; declare function a():void; function a(){} begin("D",[a,]);',
    "function a(this:void){} function b(...args:unknown[]){} function c(x=1){}",
    "if (outer) { if (inner) { function a(){} } else if (other) { function b(){} } else { function c(){} } }",
    "if (outer) { ; function a(){} ; } if (other) {function b(){};const value=0;}",
    'function a(){reply(tra(1));action("one");reply(tra(2));action(`two`);goTo(b);extern("D", b);exit();reply();goTo();extern();} function b(){}',
    "function a(){if(x){say(tra(1));reply(tra(2));goTo(b);}else{reply(tra(3)).exit();}{reply(tra(4));exit();}while(x){exit();}} function b(){}",
    'const dlg="D\\u004cG"; let other="OTHER"; begin(dlg,[unknown]);append(other,a);function a(){}',
    'function a(){} const g=()=>begin("D",[a]); extendTop("D",0,()=>goTo(a)); const f=function(){goTo(a);}; function h(x:number){goTo(a);}',
    'function a(){} fake.append("D",[a,], a); append("E", a, other,);',
    'function a(){} begin("D",[]);append("E");begin();',
    'function a(){} const l=[a]; begin("D",l); append("E",[...l, a, 1,], other);',
    'function a(){fake.say(fake.tra(1));fake.reply(tra(2)).action("x").extern(`D`, b);} function b(){}',
    'function a(){say?.(tra?.(1));reply?.(tra(2))?.goTo(b);} function b(){} begin?.("D",[a,b]);',
    "function a(){(reply(tra(1))).goTo(b);say((tra(2)));goTo((b));} function b(){}",
    'const text="\u{1F600}";\r\n// comment\r\nfunction a(){say("\u{E9}");reply(tra(1)).goTo(b);}\r\nfunction b(){}\r\nbegin("D", [a,b,]);\r\n',
    'function a(){say(tra(1));}\u2028function b(){exit();}\u2029begin("D",[a,b]);',
    String.raw`function \u0061(){s\u0061y(tra(1));fake.s\u0061y(tra(2));goTo(\u0061);}begin("D",[\u0061]);`,
];
const captures: Capture[] = [
    ...oracle.models,
    ...fs
        .readdirSync(path.join(REPO_ROOT, "server/test/td/samples"))
        .filter((f) => f.endsWith(".td"))
        .map((file) => {
            const source = fs.readFileSync(path.join(REPO_ROOT, "server/test/td/samples", file), "utf8");
            return { file, source, model: parseTDSource(source) };
        }),
    ...edges.map((source, i) => ({ file: `edge ${i}`, source, model: parseTDSource(source) })),
];
const native: DDialogData[] = [];
beforeAll(() => {
    native.push(...nativeSourceModels(captures.map((c) => c.source)));
});
describe("complete TD source models", () => {
    for (const [i, capture] of captures.entries()) {
        it(`matches native and wasm: ${i} ${capture.file}`, () => {
            expect(native[i]).toEqual(capture.model);
            expect(wasmSourceModel(capture.source)).toEqual(capture.model);
        });
    }
    it("does not retain anchors from a prior unsaved buffer", () => {
        const a = 'function first(){exit();} begin("D",[first]);';
        const b = 'function other(){exit();} begin("E",[other]);';
        expect(wasmSourceModel(a)).toEqual(parseTDSource(a));
        expect(wasmSourceModel(b)).toEqual(parseTDSource(b));
        expect(wasmSourceModel(edges[0]!)).toEqual({ blocks: [], states: [] });
        expect(wasmSourceModel(a)).toEqual(parseTDSource(a));
    });
});
