import fs from "node:fs";
import path from "node:path";
import { expect } from "vitest";
import { REPO_ROOT } from "./repo-root";
import { TranspileError } from "../common/transpile-error";
import type { TransformOutput } from "../src/core-transform";

interface Capture {
    test: string;
    kind: "td" | "tbaf";
    file: string;
    source: string;
    result?: TransformOutput;
    error?: { message: string; location: { file?: string; line?: number } };
}
interface Evaluation {
    source: string;
    expected: unknown;
}
const reference: { captures: Capture[]; evaluations: Evaluation[] } = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/core-reference.json"), "utf8"),
);
function normalize(text: string): string {
    return text
        .replaceAll(REPO_ROOT, "/fixture")
        .replaceAll(/(\/tmp\/S\d[A-Z]?-[a-z-]+)-[A-Za-z0-9]{6}(?=\/|$)/g, "$1");
}
function captured(kind: "td" | "tbaf", file: string, source: string): TransformOutput {
    const item = reference.captures.find(
        (row) =>
            row.test === expect.getState().currentTestName &&
            row.kind === kind &&
            row.file === normalize(file) &&
            row.source === source,
    );
    if (!item) throw new Error(`Missing frozen ${kind} reference for ${normalize(file)}`);
    const expand = (text: string) =>
        text.replaceAll(normalize(path.dirname(file)), path.dirname(file)).replaceAll(/\/fixture(?=\/)/g, REPO_ROOT);
    if (item.error)
        throw new TranspileError(
            expand(item.error.message),
            JSON.parse(expand(JSON.stringify(item.error.location))) as NonNullable<Capture["error"]>["location"],
        );
    if (!item.result) throw new Error("Frozen transform has no result");
    // The fixture uses JSON null for an unmapped line; the public adapter uses undefined.
    const result = JSON.parse(expand(JSON.stringify(item.result))) as TransformOutput;
    return { ...result, sourceMap: result.sourceMap.map((origin) => origin ?? undefined) };
}
export async function td(file: string, source: string): Promise<TransformOutput> {
    return captured("td", file, source);
}
export async function tbafWithSourceMap(file: string, source: string) {
    const { output, sourceMap } = captured("tbaf", file, source);
    return { output, sourceMap };
}
export function evaluations(): Evaluation[] {
    return reference.evaluations;
}
