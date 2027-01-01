import ts from "typescript";
import { expect, it } from "vitest";
import { tsslDivisionWarnings } from "../tssl-diagnostics";

const script = "/division.tssl.ts";

function warningLines(text: string): string[] {
    const files = new Map([
        [script, text],
        [
            "/folib.ts",
            "export const FLOAT1 = 1.0;\n/** @inline */\nexport function float(n: number) { return 1.0 * n; }\n" +
                "export type int = number;",
        ],
    ]);
    const options: ts.CompilerOptions = {
        noLib: true,
        module: ts.ModuleKind.ESNext,
        moduleResolution: ts.ModuleResolutionKind.Bundler,
    };
    const host = ts.createCompilerHost(options);
    host.fileExists = (name) => files.has(name);
    host.readFile = (name) => files.get(name);
    host.getSourceFile = (name, languageVersion) => {
        const content = files.get(name);
        return content === undefined ? undefined : ts.createSourceFile(name, content, languageVersion, true);
    };
    const program = ts.createProgram([...files.keys()], options, host);
    const source = program.getSourceFile(script)!;
    return tsslDivisionWarnings(ts, program.getTypeChecker(), source).map((diagnostic) => {
        expect(diagnostic.category).toBe(ts.DiagnosticCategory.Warning);
        const { line } = source.getLineAndCharacterOfPosition(diagnostic.start);
        return text.split("\n")[line]!.trim();
    });
}

it("warns at divisions with unclear operand types, including division assignments", () => {
    const text = `
declare function readNumber(): number;
let a = readNumber();
const knownInt = -0xFE;
enum Stat { Four = 4 }
const unknown = a / 2;
a /= 3;
const whole = knownInt / 2;
const alsoWhole = (a & 0xFF) / 2;
const enumDivision = Stat.Four / 2;
const remainderDivision = (a % 3) / 2;
const shiftDivision = (knownInt << 1) / 2;
const fractional = 1e1 / a;
const explicit = (1.0 * a) / 2;
const overflowingSum = (0x7FFFFFFF + 2) / 2;
a /= 2.0;
`;
    expect(warningLines(text)).toEqual([
        "const unknown = a / 2;",
        "a /= 3;",
        "const overflowingSum = (0x7FFFFFFF + 2) / 2;",
    ]);
});

it("recognizes float promotion through imports and still checks division inside a conversion", () => {
    const text = `
import { float as asFloat, FLOAT1 as one } from "./folib";
declare function readNumber(): number;
const a = readNumber();
const promoted = asFloat(a);
const fractional = promoted / 2;
const legacy = one * a / 2;
const castTooLate = asFloat(a / 2);
function float(n: number) { return n; }
const unrelated = float(a) / 2;
`;
    expect(warningLines(text)).toEqual(["const castTooLate = asFloat(a / 2);", "const unrelated = float(a) / 2;"]);
});

it("keeps the numeric type of a quotient, floor, or explicit float expression", () => {
    const text = `
declare function readNumber(): number;
declare function floor(n: number): number;
enum Stat { Fraction = 0.5 }
const a = readNumber();
const bitwise = (~a) / 2;
const rounded = floor(a) / 2;
const whole = (8 / 2) / 3;
const fractional = (a * 1.0) / 2;
const added = (2 + 0.5) / a;
const enumDivision = Stat.Fraction / a;
`;
    expect(warningLines(text)).toEqual([]);
});

it("handles an incomplete call and arithmetic that does not establish a numeric type", () => {
    const text = `
declare function readNumber(): number;
enum Stat { Name = "name" }
let a = readNumber();
const unresolved = incomplete(a) / 2;
const increment = (++a) / 2;
const assigned = (a = readNumber()) / 3;
const leftUnknown = (a * 2) / 3;
const rightUnknown = (2 * a) / 3;
const nonNumeric = Stat.Name / 3;
`;
    expect(warningLines(text)).toEqual([
        "const unresolved = incomplete(a) / 2;",
        "const increment = (++a) / 2;",
        "const assigned = (a = readNumber()) / 3;",
        "const leftUnknown = (a * 2) / 3;",
        "const rightUnknown = (2 * a) / 3;",
        "const nonNumeric = Stat.Name / 3;",
    ]);
});

it("accepts an int contract on bindings and return types", () => {
    const text = `
import type { int as Whole } from "./folib";
declare function readNumber(): number;
declare function readWhole(): Whole;
type Count = Whole;
function gcd(x: number, y: number): Count {
    return y;
}
const half = (n: Whole) => n / 2;
const quarter = (n: number): Whole => n;
let divisor: Whole;
let mult: Count;
divisor = 100;
mult = 100 + readNumber();
const cd = gcd(divisor, mult);
divisor = divisor / cd;
mult /= cd;
const fromDeclared = readWhole() / quarter(8);
const contracted: Whole = readNumber() + 1;
const sum = contracted / 2;
type Wrapped = (Whole);
function wrapped(): ((Whole)) {
    return 1;
}
let inParentheses: Wrapped = readNumber();
const parenthesized = inParentheses / wrapped();
declare const either: (() => Whole) | (() => Count);
const eitherContracted = either() / 2;
type int = (number);
let local: int = readNumber();
const parenthesizedTarget = local / 2;
`;
    expect(warningLines(text)).toEqual([]);
});

it("keeps warning without a complete int contract", () => {
    const text = `
declare function readNumber(): number;
type int = number;
type Whole = number;
type Text = string;
type Generic<T> = number;
type First = Second;
type Second = First;
let contracted: int = readNumber();
let plain: Whole = readNumber();
let text: Text = "";
let generic: Generic<string> = readNumber();
let circular: First = readNumber();
function half(n: number): Whole {
    return n / contracted;
}
const oneSided = contracted / readNumber();
const otherAlias = plain / contracted;
const textAlias = text / contracted;
const genericAlias = generic / contracted;
const circularAlias = circular / contracted;
const sum = (contracted + contracted) / 2;
declare const pick: (() => int) | (() => number);
const pickedMember = pick() / 2;
declare function floor(n: number): number;
declare const round: typeof floor | ((n: number) => number);
const roundedMember = round(contracted) / 2;
const fractional: int = 1.5;
const floatWins = fractional / readNumber();
`;
    expect(warningLines(text)).toEqual([
        "return n / contracted;",
        "const oneSided = contracted / readNumber();",
        "const otherAlias = plain / contracted;",
        "const textAlias = text / contracted;",
        "const genericAlias = generic / contracted;",
        "const circularAlias = circular / contracted;",
        "const sum = (contracted + contracted) / 2;",
        "const pickedMember = pick() / 2;",
        "const roundedMember = round(contracted) / 2;",
    ]);
});

it("accepts exact division with explicit integer contracts on operands and a function return", () => {
    const text = `
declare function readAmmoResistance(): number;
/** @tsslInteger */
function gcd(x: number, y: number): number {
    while (y != 0) {
        const next = x % y;
        x = y;
        y = next;
    }
    return x;
}
/** @tsslInteger */
let divisor: number;
/** @tsslInteger */
let mult: number;
divisor = 100;
mult = 100 + readAmmoResistance();
const cd = gcd(divisor, mult);
divisor = divisor / cd;
mult = mult / cd;
const ambiguous = readAmmoResistance() / cd;
`;
    expect(warningLines(text)).toEqual(["const ambiguous = readAmmoResistance() / cd;"]);
});

it("uses an integer contract only on the declaration it annotates", () => {
    const text = `
/** @tsslInteger Ammo resistance is an integer field. */
declare function readAmmoResistance(): number;
declare function readNumber(): number;
const known = readAmmoResistance() / 2;
const unknown = readNumber() / 2;
/** @tsslIntegerExample */
const similarTag = readNumber();
const stillUnknown = similarTag / 2;
/** @tsslInteger */
let first = readNumber(), second = readNumber();
const firstUnknown = first / 2;
const secondUnknown = second / 2;
`;
    expect(warningLines(text)).toEqual([
        "const unknown = readNumber() / 2;",
        "const stillUnknown = similarTag / 2;",
        "const firstUnknown = first / 2;",
        "const secondUnknown = second / 2;",
    ]);
});

it("requires every member of a callable union to state an integer result", () => {
    const text = `
import type { int } from "./folib";
/** @tsslInteger */
declare function taggedA(): number;
/** @tsslInteger */
declare function taggedB(): number;
declare function aliased(): int;
declare function plain(): number;
declare const contracted: typeof taggedA | typeof taggedB | typeof aliased;
declare const mixed: typeof taggedA | typeof plain;
const allMembers = contracted() / 2;
const oneMember = mixed() / 2;
`;
    expect(warningLines(text)).toEqual(["const oneMember = mixed() / 2;"]);
});
