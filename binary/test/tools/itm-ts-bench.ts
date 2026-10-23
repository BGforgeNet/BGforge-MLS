// Parses (and with `parse-serialize`, serializes) every ITM under a directory with the BUILT `@bgforge/binary`
// package, for timing against the Rust decoder. Runs under plain `node` (type stripping) after
// `pnpm -C binary build`, so it times the shipped code, not tsx over source:
//   node binary/test/tools/itm-ts-bench.ts <dir> <parse|parse-serialize>
import fs from "node:fs";
import path from "node:path";

interface Codec {
    parse(data: Uint8Array): { readonly errors?: readonly string[] };
    serialize(result: { readonly errors?: readonly string[] }): Uint8Array;
}

const [dir, mode] = process.argv.slice(2);
if (dir === undefined || (mode !== "parse" && mode !== "parse-serialize")) {
    throw new Error("usage: itm-ts-bench.ts <dir> <parse|parse-serialize>");
}

// Imported by URL at run time: the built output is not part of this package's typecheck, which runs before a build.
const built = (await import(new URL("../../out/index.js", import.meta.url).href)) as { itmParser?: Codec };
const parser = built.itmParser;
if (parser === undefined) throw new Error("binary/out does not export itmParser; run pnpm -C binary build");

// Every file read before timing starts: the in-process figure is the codec's alone.
const inputs = fs
    .readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((rel) => rel.toLowerCase().endsWith(".itm"))
    .sort()
    .map((rel) => new Uint8Array(fs.readFileSync(path.join(dir, rel))));
const start = performance.now();
let done = 0;
let bytes = 0;
for (const input of inputs) {
    const parsed = parser.parse(input);
    if (parsed.errors?.length) continue;
    // The byte total keeps the serializer's output observable.
    if (mode === "parse-serialize") bytes += parser.serialize(parsed).length;
    done++;
}
const elapsed = performance.now() - start;
console.log(`${done} ${mode} (${bytes} bytes), ${inputs.length - done} refused, inProcessMs=${elapsed.toFixed(1)}`);
