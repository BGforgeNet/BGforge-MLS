import { promises as fs } from "node:fs";
import path from "node:path";
import { defaultTransformCore, type Snapshot } from "@bgforge/transform-core";
import { transform, type TransformOutput } from "./core-transform";
import { TranspileError } from "../common/transpile-error";

// Core identities use URI separators; public locations keep the host's native path spelling.
function coreIdentity(file: string): string {
    return path.sep === "\\" ? file.replaceAll("\\", "/") : file;
}
function hostIdentity(file: string): string {
    return path.sep === "\\" ? file.replaceAll("/", "\\") : file;
}

async function read(file: string): Promise<string | null> {
    try {
        return await fs.readFile(file, "utf8");
    } catch (error) {
        if (
            error instanceof Error &&
            "code" in error &&
            (error.code === "ENOENT" || error.code === "ENOTDIR" || error.code === "EISDIR")
        )
            return null;
        throw error;
    }
}
function record(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}
function exportTarget(value: unknown, subpath: string): string | null {
    if (typeof value === "string") return value;
    if (!record(value)) return null;
    if (Object.keys(value).some((key) => key.startsWith("."))) {
        if (Object.hasOwn(value, subpath)) return exportTarget(value[subpath], subpath);
        const patterns = Object.entries(value).sort(
            ([a], [b]) => b.indexOf("*") - a.indexOf("*") || b.length - a.length,
        );
        for (const [key, target] of patterns) {
            const star = key.indexOf("*");
            if (star === -1 || !subpath.startsWith(key.slice(0, star)) || !subpath.endsWith(key.slice(star + 1)))
                continue;
            const selected = exportTarget(target, subpath);
            if (selected !== null)
                return selected.replaceAll("*", subpath.slice(star, subpath.length - key.length + star + 1));
        }
        return null;
    }
    for (const [condition, target] of Object.entries(value)) {
        if (["import", "default"].includes(condition)) {
            const selected = exportTarget(target, subpath);
            if (selected !== null) return selected;
        }
    }
    return null;
}
async function fileSnapshot(base: string, extensionless: boolean, relative = true): Promise<Snapshot | null> {
    const candidates = extensionless
        ? [
              ...(relative ? [`${base}.d.ts`, `${base}.ts`, `${base}/index.ts`] : []),
              base,
              `${base}.tsx`,
              `${base}.ts`,
              `${base}.jsx`,
              `${base}.js`,
              `${base}/index.ts`,
              `${base}/index.js`,
          ]
        : [base];
    for (const candidate of candidates) {
        // Candidate order defines declaration precedence.
        // oxlint-disable-next-line no-await-in-loop
        const text = await read(candidate);
        if (text !== null) {
            // Imported modules use canonical identities; the entry keeps the caller's identity.
            // oxlint-disable-next-line no-await-in-loop
            return { id: await fs.realpath(candidate), revision: "disk", text };
        }
    }
    return null;
}

function probesSourceSuffixes(file: string): boolean {
    return !/\.(?:[cm]?[jt]s|[jt]sx|td|tbaf)$/i.test(file);
}

/** Resolves source snapshots only. Evaluation and output writes are outside this host. */
async function load(importer: string, specifier: string): Promise<Snapshot | null> {
    let directory = path.dirname(importer);
    try {
        directory = path.dirname(await fs.realpath(importer));
    } catch (error) {
        if (!(error instanceof Error && "code" in error && error.code === "ENOENT")) throw error;
    }
    if (specifier.startsWith(".") || path.isAbsolute(specifier)) {
        return fileSnapshot(path.resolve(directory, specifier), probesSourceSuffixes(specifier));
    }
    const parts = specifier.split("/");
    const packageName = parts.slice(0, specifier.startsWith("@") ? 2 : 1).join("/");
    const subpath = specifier.slice(packageName.length);
    for (;;) {
        const root = path.join(directory, "node_modules", packageName);
        // Package lookup proceeds from the importer towards the filesystem root.
        // oxlint-disable-next-line no-await-in-loop
        const manifestText = await read(path.join(root, "package.json"));
        if (manifestText !== null) {
            const manifest: unknown = JSON.parse(manifestText);
            if (!record(manifest)) throw new Error(`Invalid package manifest for ${packageName}`);
            const subpathExports =
                record(manifest.exports) && Object.keys(manifest.exports).some((key) => key.startsWith("."));
            const target =
                manifest.exports !== undefined
                    ? subpath && !subpathExports
                        ? null
                        : exportTarget(manifest.exports, subpath ? `.${subpath}` : ".")
                    : subpath.slice(1) || "index";
            return target === null
                ? null
                : fileSnapshot(path.resolve(root, target), probesSourceSuffixes(target), false);
        }
        const parent = path.dirname(directory);
        if (parent === directory) return null;
        directory = parent;
    }
}

async function run(kind: "td" | "tbaf", filePath: string, text: string): Promise<TransformOutput> {
    if (path.extname(filePath).toLowerCase() !== `.${kind}`) throw new Error(`${filePath} is not a .${kind} file`);
    const entry = coreIdentity(filePath);
    const locationFile = (file: string) => (file === entry ? filePath : hostIdentity(file));
    try {
        const result = await transform(
            defaultTransformCore(),
            kind,
            {
                entry: { id: entry, revision: "buffer", text },
                modules: [],
                resolutions: [],
                translation: { policy: "source" },
            },
            async (importer, specifier) => {
                const source = await load(importer, specifier);
                return source ? { ...source, id: coreIdentity(source.id) } : null;
            },
        );
        if (path.sep === "/") return result;
        return {
            ...result,
            sourceMap: result.sourceMap.map((origin) =>
                origin ? { ...origin, file: locationFile(origin.file) } : undefined,
            ),
        };
    } catch (error) {
        if (path.sep === "\\" && error instanceof TranspileError && error.location.file) {
            throw new TranspileError(
                error.message,
                { ...error.location, file: locationFile(error.location.file) },
                error,
            );
        }
        throw TranspileError.wrap(error, { file: filePath });
    }
}

export async function td(filePath: string, text: string) {
    return run("td", filePath, text);
}
export async function tbafWithSourceMap(filePath: string, text: string) {
    const { output, sourceMap } = await run("tbaf", filePath, text);
    return { output, sourceMap };
}
export async function tbaf(filePath: string, text: string): Promise<string> {
    const result = await tbafWithSourceMap(filePath, text);
    return result.output;
}
