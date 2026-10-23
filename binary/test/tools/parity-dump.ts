// Dumps a corpus of one resource type for a Rust/TypeScript parity check: every readable resource of the type in
// each install through `openGame`, every file of the type under a directory tree, and one copy with a broken
// signature that both decoders must refuse. Usage, with an absolute output directory:
//   pnpm exec tsx binary/test/tools/parity-dump.ts <out-dir> [--ext <ext>] <name>=<game-dir>... [--tree <name>=<dir>]...
// `--ext` defaults to itm.
import fs from "node:fs";
import path from "node:path";
import { openGame } from "../../src/archive/game";

const args = process.argv.slice(2);
const extAt = args.indexOf("--ext");
const ext = extAt === -1 ? "itm" : args.splice(extAt, 2)[1]?.toLowerCase();
const [outDir, ...specs] = args;
if (ext === undefined || outDir === undefined || !path.isAbsolute(outDir) || specs.length === 0) {
    throw new Error(
        "usage: parity-dump.ts <absolute-out-dir> [--ext <ext>] <name>=<game-dir>... [--tree <name>=<dir>]...",
    );
}

function nameAndDir(spec: string): [string, string] {
    const at = spec.indexOf("=");
    if (at <= 0) throw new Error(`expected <name>=<dir>, got ${spec}`);
    return [spec.slice(0, at), path.resolve(spec.slice(at + 1))];
}

function filesUnder(dir: string): string[] {
    return fs
        .readdirSync(dir, { recursive: true, encoding: "utf8" })
        .filter((rel) => rel.toLowerCase().endsWith(`.${ext}`) && fs.statSync(path.join(dir, rel)).isFile())
        .sort();
}

let firstDumped: string | undefined;
for (let i = 0; i < specs.length; i++) {
    const tree = specs[i] === "--tree";
    const spec = tree ? specs[++i] : specs[i];
    if (spec === undefined) throw new Error("--tree needs <name>=<dir>");
    const [name, dir] = nameAndDir(spec);
    const target = path.join(outDir, name);
    fs.mkdirSync(target, { recursive: true });
    let written = 0;
    let unreadable = 0;
    if (tree) {
        for (const rel of filesUnder(dir)) {
            // Mods ship same-named resources, so the source path names the copy.
            const dest = path.join(target, rel.replaceAll(path.sep, "__"));
            fs.copyFileSync(path.join(dir, rel), dest);
            firstDumped ??= dest;
            written++;
        }
    } else {
        const game = openGame(dir, { mode: "weidu" });
        for (const ref of game.list()) {
            if (ref.ext?.toLowerCase() !== ext) continue;
            if (!game.canRead(ref.resref, ref.type)) {
                unreadable++;
                continue;
            }
            const dest = path.join(target, `${ref.resref.toLowerCase()}.${ext}`);
            fs.writeFileSync(dest, game.read(ref.resref, ref.type));
            firstDumped ??= dest;
            written++;
        }
    }
    console.log(`${name}: ${written} written, ${unreadable} unreadable`);
}

if (firstDumped === undefined) throw new Error(`no ${ext} was dumped, so there is no file to corrupt for the control`);
const control = path.join(outDir, "control");
fs.mkdirSync(control, { recursive: true });
const corrupted = fs.readFileSync(firstDumped);
corrupted.set([0x58, 0x58, 0x58, 0x58], 0); // "XXXX": no format's signature
fs.writeFileSync(path.join(control, `bad-signature.${ext}`), corrupted);
console.log("control: 1 written, 0 unreadable");
