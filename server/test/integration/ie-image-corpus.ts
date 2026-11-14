/** Enumerate physically stored images without extracting or resolving away duplicate copies. */
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { openBif } from "../../../binary/src/archive/bif";
import { fileSource } from "../../../binary/src/archive/byte-source";
import { parseKey } from "../../../binary/src/archive/key";
import { resourceTypeExt } from "../../../binary/src/archive/resource-type";
import { openGame } from "../../../binary/src/archive/game";

export interface Member {
    group: string;
    name: string;
    bytes: Uint8Array;
}
export interface Exclusion {
    group: string;
    name: string;
    reason: string;
}
export function walk(dir: string): string[] {
    return fs
        .readdirSync(dir, { withFileTypes: true })
        .flatMap((e) => {
            const file = path.join(dir, e.name);
            return fs.statSync(file).isDirectory() ? walk(file) : [file];
        })
        .sort();
}
const wanted = (ext: string | undefined, extensions: readonly string[]): boolean =>
    ext !== undefined && extensions.includes(ext);
export function enumerate(
    root: string,
    consume: (member: Member) => void,
    excluded: Exclusion[],
    progress: (line: string) => void,
    extensions: readonly string[] = ["bam", "bamc", "bmp"],
): void {
    const games = path.join(root, "tmp/games");
    const external = path.join(root, "external");
    for (const area of [games, external])
        for (const file of walk(area)) {
            const ext = path.extname(file).slice(1).toLowerCase();
            if (wanted(ext, extensions))
                consume({
                    group: `loose:${path.relative(root, area)}/${path.relative(area, file).split(path.sep)[0]}`,
                    name: path.relative(root, file),
                    bytes: new Uint8Array(fs.readFileSync(file)),
                });
        }
    for (const entry of fs.readdirSync(games, { withFileTypes: true })) {
        const game = path.join(games, entry.name);
        if (!fs.statSync(game).isDirectory()) continue;
        const files = walk(game);
        const archives = files.filter((file) => /\.(?:bif|cbf)$/i.test(file));
        const archivePaths = new Map(
            archives.map((file) => [path.relative(game, file).replaceAll("\\", "/").toLowerCase(), file]),
        );
        const installedPaths = new Map<string, string>();
        if (files.some((file) => path.dirname(file) === game && path.basename(file).toLowerCase() === "chitin.key")) {
            const installed = openGame(game);
            try {
                for (const r of installed.key.resources) {
                    const location = installed.locate(r.resref, r.type);
                    const winner = installed.key.lookup(r.resref, r.type);
                    const name =
                        winner === undefined
                            ? undefined
                            : installed.key.bifs[winner.bifIndex]?.name.toLowerCase().replaceAll("\\", "/");
                    if (location?.kind === "bif" && name) installedPaths.set(name, location.archivePath);
                }
            } finally {
                installed.close();
            }
        }
        for (const file of archives) {
            const archive = openBif(fileSource(file));
            try {
                for (const [ordinal, e] of archive.fileEntries.entries()) {
                    const ext = resourceTypeExt(e.type);
                    if (wanted(ext, extensions))
                        consume({
                            group: `stored:${entry.name}`,
                            name: `${path.relative(root, file)}#${ordinal}:${e.fileIndex}.${ext}`,
                            bytes: archive.readFileEntry(e),
                        });
                }
            } finally {
                archive.close();
            }
            progress(`stored ${path.relative(root, file)}`);
        }
        for (const file of files.filter((f) => /\.key$/i.test(f))) {
            const key = parseKey(new Uint8Array(fs.readFileSync(file)));
            const group = `key:${path.relative(root, file)}`;
            const byArchive = new Map<number, (typeof key.resources)[number][]>();
            for (const resource of key.resources)
                if (wanted(resource.ext, extensions)) {
                    const list = byArchive.get(resource.bifIndex) ?? [];
                    list.push(resource);
                    byArchive.set(resource.bifIndex, list);
                }
            for (const [index, resources] of byArchive) {
                const name = key.bifs[index]?.name.toLowerCase().replaceAll("\\", "/");
                const exact =
                    name === undefined
                        ? undefined
                        : (archivePaths.get(name) ?? archivePaths.get(name.replace(/\.bif$/, ".cbf")));
                const suffix =
                    name === undefined
                        ? []
                        : archives.filter(
                              (p) =>
                                  p.toLowerCase().replaceAll("\\", "/").endsWith(`/${name}`) ||
                                  path.basename(p).toLowerCase() === path.basename(name).replace(/\.bif$/, ".cbf"),
                          );
                // The live install resolves data-root precedence, including duplicate cache copies.
                // Backup KEYs still use their own archive indices and entries below.
                const resolved =
                    exact ??
                    (name === undefined ? undefined : installedPaths.get(name)) ??
                    (suffix.length === 1 ? suffix[0] : undefined);
                if (!resolved && suffix.length > 1) throw new Error(`Ambiguous namespace archive: ${group}: ${name}`);
                if (!resolved) {
                    for (const r of resources)
                        excluded.push({
                            group,
                            name: `${r.resref}.${r.ext}#${index}:${r.fileIndex}`,
                            reason: `archive unavailable: ${name ?? "invalid index"}`,
                        });
                    continue;
                }
                const archive = openBif(fileSource(resolved));
                try {
                    for (const r of resources)
                        consume({
                            group,
                            name: `${path.relative(root, file)}#${r.resref}.${r.ext}:${index}:${r.fileIndex}`,
                            bytes: archive.readFile(r.fileIndex),
                        });
                } finally {
                    archive.close();
                }
            }
            progress(group);
        }
        for (const file of files.filter((f) => /\.dat$/i.test(f))) {
            if (/^unins\d+\.dat$/i.test(path.basename(file))) {
                excluded.push({
                    group: `dat:${entry.name}`,
                    name: path.relative(root, file),
                    reason: "uninstaller data",
                });
                continue;
            }
            dat(file, root, entry.name, consume, excluded, extensions);
            progress(`dat ${path.relative(root, file)}`);
        }
    }
}
function dat(
    file: string,
    root: string,
    game: string,
    consume: (member: Member) => void,
    excluded: Exclusion[],
    extensions: readonly string[],
): void {
    const fd = fs.openSync(file, "r");
    function read(at: number, length: number): Buffer {
        const bytes = Buffer.alloc(length);
        if (fs.readSync(fd, bytes, 0, length, at) !== length)
            throw new Error(`Short DAT read: ${path.relative(root, file)}`);
        return bytes;
    }
    try {
        const size = fs.fstatSync(fd).size;
        if (size < 12) {
            excluded.push({
                group: `dat:${game}`,
                name: path.relative(root, file),
                reason: "not an archive: short footer",
            });
            return;
        }
        const footer = read(size - 12, 12);
        const troika = ["1TAD", " TAD"].includes(footer.toString("ascii", 0, 4));
        const dat2 = !troika && footer.readUInt32LE(8) === size;
        if (!troika && !dat2) {
            excluded.push({
                group: `dat:${game}`,
                name: path.relative(root, file),
                reason: "not an archive: footer identity",
            });
            return;
        }
        const tableLength = troika ? footer.readUInt32LE(8) : footer.readUInt32LE(4);
        const table = read(size - (troika ? tableLength : 8 + tableLength), tableLength);
        const count = table.readUInt32LE(0);
        let at = 4;
        for (let i = 0; i < count; i++) {
            const length = table.readUInt32LE(at);
            at += 4;
            const name = table.toString("latin1", at, at + length).replaceAll("\0", "");
            at += length;
            let compressed: boolean,
                directory = false,
                packed: number,
                real: number,
                start: number;
            if (troika) {
                const flags = table.readUInt32LE(at + 4);
                directory = (flags & 0x400) !== 0;
                compressed = (flags & 2) !== 0;
                real = table.readUInt32LE(at + 8);
                packed = table.readUInt32LE(at + 12);
                start = table.readUInt32LE(at + 16);
                at += game === "toee" ? 32 : 20;
            } else {
                compressed = table[at] !== 0;
                real = table.readUInt32LE(at + 1);
                packed = table.readUInt32LE(at + 5);
                start = table.readUInt32LE(at + 9);
                at += 13;
            }
            if (directory || !wanted(path.extname(name).slice(1).toLowerCase(), extensions)) continue;
            const payload = read(start, compressed ? packed : real);
            const bytes = compressed ? zlib.inflateSync(payload, { maxOutputLength: Math.max(real, 1) }) : payload;
            if (bytes.length !== real) throw new Error(`DAT entry size differs: ${name}`);
            consume({
                group: `dat:${game}`,
                name: `${path.relative(root, file)}#${i}:${name}`,
                bytes: new Uint8Array(bytes),
            });
        }
    } finally {
        fs.closeSync(fd);
    }
}
