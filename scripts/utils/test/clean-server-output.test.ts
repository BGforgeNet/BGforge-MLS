import fs from "node:fs";
import path from "node:path";
import { afterEach, expect, test } from "vitest";
import { cleanServerOutput } from "../src/clean-server-output.ts";

const scratch = path.resolve(import.meta.dirname, "../../../tmp");
fs.mkdirSync(scratch, { recursive: true });
const roots: string[] = [];
afterEach(() => {
    for (const root of roots.splice(0)) fs.rmSync(root, { recursive: true });
});

test("packaging removes generated bundles and preserves data and unrelated files", () => {
    const root = fs.mkdtempSync(path.join(scratch, "package-output-"));
    roots.push(root);
    const output = path.join(root, "server/out");
    fs.mkdirSync(path.join(output, "sslc-emscripten-noderawfs"), { recursive: true });
    for (const name of [
        "obsolete-worker.js",
        "server.js.map",
        "formats-ie.wasm",
        "td-runtime.d.ts",
        "completion.test.json",
        "notes.txt",
    ])
        fs.writeFileSync(path.join(output, name), "keep data");
    fs.writeFileSync(path.join(output, "sslc-emscripten-noderawfs/package.json"), "{}");
    expect(() => cleanServerOutput(root)).toThrow(/Unexpected.*notes.txt/);
    expect(fs.readdirSync(output).sort()).toEqual(["completion.test.json", "notes.txt"]);
    expect(fs.readFileSync(path.join(output, "completion.test.json"), "utf8")).toBe("keep data");
});

test("packaging accepts a missing generated output directory", () => {
    const root = fs.mkdtempSync(path.join(scratch, "package-output-"));
    roots.push(root);
    expect(() => cleanServerOutput(root)).not.toThrow();
});
