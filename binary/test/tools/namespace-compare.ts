// Compares the Rust archive index (`fgbin archive list` / `fgbin archive hash`) with `openGame()` on one install.
// Builds the same lines the Rust side writes: per resource the winner's origin, `canRead` and `locate`, and with a
// type given, the sha256 of every readable resource of that type. Prints the class counts that show which branches
// the install exercised (override winners, unreadable resources, compressed archives per type) and fails on any line
// only one side has.
// Usage: pnpm exec tsx binary/test/tools/namespace-compare.ts <game> <rust-list.tsv> [<ext> <rust-hash.tsv>]
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { openGame } from "../../src/archive/game";
import { resourceTypeCode, resourceTypeExt } from "../../src/archive/resource-type";

const [gameArg, rustList, ext, rustHash] = process.argv.slice(2);
if (gameArg === undefined || rustList === undefined || (ext !== undefined && rustHash === undefined)) {
    throw new Error("usage: namespace-compare.ts <game> <rust-list.tsv> [<ext> <rust-hash.tsv>]");
}
const gameDir = path.resolve(gameArg);
const game = openGame(gameDir);

const signatures = new Map<string, string>();
/** The archive's 8-byte signature: `BIFFV1  `, `BIF V1.0` or `BIFCV1.0`. */
function signatureOf(archive: string): string {
    let known = signatures.get(archive);
    if (known === undefined) {
        const fd = fs.openSync(archive, "r");
        try {
            const head = Buffer.alloc(8);
            fs.readSync(fd, head, 0, 8, 0);
            known = head.toString("latin1");
        } finally {
            fs.closeSync(fd);
        }
        signatures.set(archive, known);
    }
    return known;
}

const counts = { resources: 0, overrideWinners: 0, unreadable: 0 };
const compressedByType = new Map<string, number>();
const lines: string[] = [];
for (const r of game.list()) {
    counts.resources++;
    if (r.bif.startsWith("override/")) counts.overrideWinners++;
    const readable = game.canRead(r.resref, r.type);
    if (!readable) counts.unreadable++;
    const loc = game.locate(r.resref, r.type);
    let where = "-";
    if (loc?.kind === "file") where = `file:${path.relative(gameDir, loc.path)}`;
    else if (loc?.kind === "bif") {
        where = `bif:${path.relative(gameDir, loc.archivePath)}:${loc.entry}:${loc.tileset}`;
        if (signatureOf(loc.archivePath) !== "BIFFV1  ") {
            const name = resourceTypeExt(r.type) ?? String(r.type);
            compressedByType.set(name, (compressedByType.get(name) ?? 0) + 1);
        }
    }
    lines.push(`${r.resref}\t${r.type}\t${r.bif}\t${readable}\t${where}`);
}

const failures: string[] = [];
function compare(what: string, ours: readonly string[], rustFile: string): void {
    const theirs = fs
        .readFileSync(rustFile, "utf8")
        .split("\n")
        .filter((l) => l !== "");
    const rustSet = new Set(theirs);
    const tsSet = new Set(ours);
    const tsOnly = ours.filter((l) => !rustSet.has(l));
    const rustOnly = theirs.filter((l) => !tsSet.has(l));
    console.log(`${what}: ${ours.length} TypeScript lines, ${theirs.length} Rust lines`);
    for (const l of tsOnly.slice(0, 20)) failures.push(`${what}: TypeScript only: ${l}`);
    for (const l of rustOnly.slice(0, 20)) failures.push(`${what}: Rust only: ${l}`);
    if (tsOnly.length + rustOnly.length > 40) failures.push(`${what}: ${tsOnly.length} + ${rustOnly.length} in all`);
}

console.log(JSON.stringify(counts));
console.log(`winners in compressed archives by type: ${JSON.stringify(Object.fromEntries(compressedByType))}`);
compare("list", lines, rustList);

if (ext !== undefined && rustHash !== undefined) {
    const type = resourceTypeCode(ext);
    if (type === undefined) throw new Error(`unknown resource extension ${ext}`);
    const hashes: string[] = [];
    let inCompressed = 0;
    for (const r of game.list()) {
        if (r.type !== type || !game.canRead(r.resref, type)) continue;
        const loc = game.locate(r.resref, type);
        if (loc?.kind === "bif" && signatureOf(loc.archivePath) === "BIFCV1.0") inCompressed++;
        let digest: string;
        try {
            digest = createHash("sha256").update(game.read(r.resref, type)).digest("hex");
        } catch (error) {
            digest = `error: ${error instanceof Error ? error.message : String(error)}`;
        }
        hashes.push(`${r.resref}\t${digest}`);
    }
    console.log(`${ext}: ${hashes.length} readable, ${inCompressed} of them in BIFCV1.0 archives`);
    compare(`hash ${ext}`, hashes, rustHash);
}
game.close();

if (failures.length > 0) {
    console.error(failures.join("\n"));
    process.exitCode = 1;
}
