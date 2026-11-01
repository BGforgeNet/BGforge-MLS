// Times the ITM codecs over one directory, each variant in its own process, in interleaved rounds: native Rust
// decode, decode with every field read, and decode plus encode; the wasm decoder under Node; the TypeScript CLI's
// --parse-only; a built-package TypeScript parse and parse plus serialize; and bare Node start-up. Prints each
// variant's process wall time and, where the variant reports it, its in-process codec time (files read beforehand),
// as median and range in milliseconds. Usage (repo root, after `pnpm -C binary build` and the two cargo builds):
//   pnpm exec tsx binary/test/tools/itm-bench.ts <dir> <formats_ie_wasm.wasm> <fgbin> [rounds]
import { spawnSync } from "node:child_process";
import os from "node:os";

const [dir, wasm, fgbin, roundsArg] = process.argv.slice(2);
if (dir === undefined || wasm === undefined || fgbin === undefined) {
    throw new Error("usage: itm-bench.ts <dir> <formats_ie_wasm.wasm> <fgbin> [rounds]");
}
const rounds = Number(roundsArg ?? 7);
const node = process.execPath;
const variants: Record<string, readonly string[]> = {
    "node-startup": [node, "-e", ""],
    "rust-decode": [fgbin, "itm", "decode-only", dir],
    "rust-decode-json": [fgbin, "itm", "decode-json", dir],
    "rust-decode-encode": [fgbin, "itm", "decode-encode", dir],
    "wasm-decode": [node, "binary/test/tools/itm-wasm-bench.ts", wasm, dir],
    "ts-cli-parse-only": [node, "binary/out/cli.js", dir, "-r", "-q", "--parse-only", "--jobs", "1"],
    "ts-parse": [node, "binary/test/tools/itm-ts-bench.ts", dir, "parse"],
    "ts-parse-serialize": [node, "binary/test/tools/itm-ts-bench.ts", dir, "parse-serialize"],
};

/** Generous: the slowest variant runs for seconds; a hang fails the run instead of stalling it. */
const RUN_TIMEOUT_MS = 300_000;
const wall: Record<string, number[]> = {};
const inProcess: Record<string, number[]> = {};
console.error(
    `load before: ${os
        .loadavg()
        .map((l) => l.toFixed(2))
        .join(" ")}`,
);
for (let round = 1; round <= rounds; round++) {
    for (const [name, [command, ...args]] of Object.entries(variants)) {
        if (command === undefined) throw new Error(`${name}: empty command`);
        const start = performance.now();
        const run = spawnSync(command, args, { encoding: "utf8", timeout: RUN_TIMEOUT_MS });
        const ms = performance.now() - start;
        if (run.status !== 0) throw new Error(`${name} exited ${run.status}: ${run.stderr}`);
        if (round === 1) console.error(`${name}: ${run.stdout.trim()}`);
        (wall[name] ??= []).push(ms);
        const reported = /inProcessMs=([\d.]+)/.exec(run.stdout)?.[1];
        if (reported !== undefined) (inProcess[name] ??= []).push(Number(reported));
    }
    console.error(`round ${round}/${rounds} done`);
}
console.error(
    `load after: ${os
        .loadavg()
        .map((l) => l.toFixed(2))
        .join(" ")}`,
);

function summary(xs: readonly number[] | undefined): string | undefined {
    if (xs === undefined) return undefined;
    const sorted = [...xs].sort((a, b) => a - b);
    return `${sorted[Math.floor(sorted.length / 2)]?.toFixed(1)} (${sorted[0]?.toFixed(1)}-${sorted.at(-1)?.toFixed(1)})`;
}
for (const name of Object.keys(variants)) {
    console.log(JSON.stringify({ variant: name, wallMs: summary(wall[name]), inProcessMs: summary(inProcess[name]) }));
}
