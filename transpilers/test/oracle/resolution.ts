import fs from "node:fs";
import path from "node:path";
import { bundle } from "../../common/bundle";
import type { PrepareRequest, Snapshot } from "./differential";

export interface ResolutionCase {
    name: string;
    files: Record<string, string>;
    entry: string;
    expected: unknown;
}
/** Executes the baseline on an isolated copy of the supplied snapshot graph. */
export async function baselineBundle(root: string, item: ResolutionCase): Promise<unknown> {
    const directory = fs.mkdtempSync(path.join(root, "tmp/S1-resolution-"));
    try {
        for (const [file, text] of Object.entries(item.files)) {
            const target = path.join(directory, file);
            fs.mkdirSync(path.dirname(target), { recursive: true });
            fs.writeFileSync(target, text);
        }
        const entry = path.join(directory, item.entry);
        const result = await bundle(entry, item.files[item.entry] ?? "");
        return JSON.parse(JSON.stringify(result).replaceAll(directory, "/graph")) as unknown;
    } catch (error) {
        return { refusal: (error instanceof Error ? error.message : String(error)).replaceAll(directory, "/graph") };
    } finally {
        fs.rmSync(directory, { recursive: true, force: true });
    }
}
/** Resolves snapshot identities with the baseline's relative declaration-first policy. Package export maps
 * stay a host concern; the host receives the original package specifier rather than a guessed disk path. */
export function snapshotHost(
    files: Record<string, string>,
): (importer: string, specifier: string) => Promise<Snapshot | null> {
    return async (importer, specifier) => {
        let candidates: string[];
        if (specifier.startsWith(".")) {
            const base = path.posix.normalize(path.posix.join(path.posix.dirname(importer), specifier));
            candidates = path.posix.extname(specifier) ? [base] : [`${base}.d.ts`, `${base}.ts`, `${base}/index.ts`];
        } else {
            const parts = specifier.split("/");
            const packageName = specifier.startsWith("@") ? parts.slice(0, 2).join("/") : parts[0];
            const base = `/graph/node_modules/${packageName}`;
            const manifestText = files[`${base}/package.json`];
            if (!manifestText) return null;
            const manifest = JSON.parse(manifestText) as {
                exports?: Record<string, string>;
                module?: string;
                main?: string;
            };
            const subpath = specifier.slice(packageName?.length ?? 0);
            const exported = manifest.exports?.[subpath ? `.${subpath}` : "."];
            const target = exported ?? manifest.module ?? manifest.main ?? "index.ts";
            candidates = [path.posix.normalize(`${base}/${target}`)];
        }
        const id = candidates.find((candidate) => Object.hasOwn(files, candidate));
        return id ? await Promise.resolve({ id, revision: "1", text: files[id] ?? "" }) : null;
    };
}
export function resolutionRequest(item: ResolutionCase): PrepareRequest {
    return {
        entry: { id: `/graph/${item.entry}`, revision: "unsaved", text: item.files[item.entry] ?? "" },
        modules: [],
        resolutions: [],
        translation: { policy: "source" },
    };
}
