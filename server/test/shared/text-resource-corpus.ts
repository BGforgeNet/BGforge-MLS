/** Enumerates physical text resources separately from the effective install namespace. */
import fs from "node:fs";
import path from "node:path";
import { fileSource, openBif, openGame, parseKey, type BifArchive } from "@bgforge/binary/archive";

export interface TextResourceInput {
    readonly category: "effective" | "archive" | "loose" | "external";
    readonly name: string;
    readonly bytes: Uint8Array;
}

/** Follows linked corpus roots but visits a real directory only once per root. */
export function physicalFiles(root: string): string[] {
    const visited = new Set<string>();
    const files: string[] = [];
    function walk(dir: string): void {
        const real = fs.realpathSync(dir);
        if (visited.has(real)) return;
        visited.add(real);
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
            if (entry.name === ".git") continue;
            const file = path.join(dir, entry.name);
            const stat = entry.isSymbolicLink() ? fs.statSync(file) : entry;
            if (stat.isDirectory()) walk(file);
            else if (stat.isFile()) files.push(file);
        }
    }
    if (fs.existsSync(root)) walk(root);
    return files.sort();
}

/** Every matching stored KEY row, even if another KEY row or an override shadows it. */
export function* installedTextResources(root: string, extension: "ids" | "2da"): Generator<TextResourceInput> {
    const files = physicalFiles(root);
    const keys = files.filter((file) => path.extname(file).toLowerCase() === ".key");
    const main = keys.find((file) => path.relative(root, file).toLowerCase() === "chitin.key");
    if (main) {
        const game = openGame(root, { mode: "weidu" });
        try {
            for (const ref of game.list().filter((candidate) => candidate.ext === extension)) {
                yield {
                    category: "effective",
                    name: `${ref.resref}.${extension}`,
                    bytes: game.read(ref.resref, ref.type),
                };
            }
        } finally {
            game.close();
        }
    }
    const byRelative = new Map(
        files.map((file) => [path.relative(root, file).replaceAll(path.sep, "/").toLowerCase(), file]),
    );
    const archives = new Map<string, BifArchive>();
    try {
        for (const keyFile of keys) {
            const key = parseKey(fs.readFileSync(keyFile));
            for (const [index, resource] of key.resources.entries()) {
                if (resource.ext !== extension) continue;
                const bif = key.bifs[resource.bifIndex];
                if (!bif) throw new Error(`No BIF ${resource.bifIndex} in ${keyFile}`);
                const relative = bif.name.toLowerCase();
                const direct = byRelative.get(relative);
                const matches = direct
                    ? [direct]
                    : [...byRelative].filter(([name]) => name.endsWith(`/${relative}`)).map(([, file]) => file);
                if (matches.length !== 1)
                    throw new Error(`${keyFile}: ${bif.name} resolves to ${matches.length} files`);
                const file = matches[0]!;
                let archive = archives.get(file);
                if (!archive) {
                    archive = openBif(fileSource(file));
                    archives.set(file, archive);
                }
                yield {
                    category: "archive",
                    name: `${path.relative(root, keyFile)}:${index}:${resource.resref}.${extension}`,
                    bytes: archive.readFile(resource.fileIndex),
                };
            }
        }
    } finally {
        for (const archive of archives.values()) archive.close();
    }
    for (const file of files.filter((candidate) => path.extname(candidate).toLowerCase() === `.${extension}`)) {
        yield { category: "loose", name: path.relative(root, file), bytes: fs.readFileSync(file) };
    }
}

export function* externalTextResources(root: string, extension: "ids" | "2da"): Generator<TextResourceInput> {
    for (const file of physicalFiles(root).filter(
        (candidate) => path.extname(candidate).toLowerCase() === `.${extension}`,
    )) {
        yield { category: "external", name: path.relative(root, file), bytes: fs.readFileSync(file) };
    }
}
