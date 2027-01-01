/**
 * TD runtime injection and host overrides for the TD TypeScript plugin.
 * Resolves the td-runtime.d.ts path, injects it into the project file list,
 * and overrides compilation settings to exclude DOM types.
 */

import type ts from "typescript";
import * as path from "path";
import * as fs from "fs";
import { tdProjectSettings } from "@bgforge/shared/td-project-settings";

/** Result of resolving the runtime file path. */
interface RuntimeResolution {
    readonly path: string;
    readonly exists: boolean;
}

/**
 * Resolve the td-runtime.d.ts file path from the plugin's own directory.
 * VSIX: the plugin is node_modules/bgforge-td-plugin/index.js and the runtime server/out/td-runtime.d.ts.
 * npm (@bgforge/mls-server): the plugin is bundled to out/td-plugin.js, beside out/td-runtime.d.ts.
 */
export function resolveRuntimePath(pluginDir: string = __dirname): RuntimeResolution {
    const vsixPath = path.resolve(pluginDir, "../../server/out/td-runtime.d.ts");
    const npmPath = path.resolve(pluginDir, "td-runtime.d.ts");
    if (fs.existsSync(vsixPath)) {
        return { path: vsixPath, exists: true };
    }
    if (fs.existsSync(npmPath)) {
        return { path: npmPath, exists: true };
    }
    return { path: vsixPath, exists: false };
}

/**
 * Check whether a file name has the .td extension.
 */
export function isTdFile(fileName: string): boolean {
    return fileName.endsWith(".td");
}

/**
 * Override the language service host to inject td-runtime.d.ts and
 * exclude DOM lib for projects containing .td files.
 */
export function overrideHost(host: ts.LanguageServiceHost, resolvedPath: string, tsModule: typeof ts): void {
    // Inject td-runtime.d.ts into the project's file list.
    // getExternalFiles does not reliably add files to inferred projects.
    const originalGetScriptFileNames = host.getScriptFileNames.bind(host);
    host.getScriptFileNames = () => {
        const files: string[] = originalGetScriptFileNames();
        if (!files.some((f: string) => isTdFile(f))) return files;
        if (files.includes(resolvedPath)) return files;
        return [...files, resolvedPath];
    };

    // Exclude DOM lib for projects containing .td files to avoid unrelated
    // completions (RemotePlayback, XMLHttpRequestUpload, etc.).
    // Without a tsconfig, TypeScript loads the default lib which includes DOM.
    const originalGetCompilationSettings = host.getCompilationSettings.bind(host);
    host.getCompilationSettings = () => {
        const settings = originalGetCompilationSettings();
        // Use current host method (not stale pre-override reference) so that
        // files added by other plugins or tsserver updates are seen.
        const allFiles: string[] = host.getScriptFileNames();
        if (!allFiles.some((f: string) => isTdFile(f))) {
            return settings;
        }
        return { ...settings, ...tdProjectSettings(tsModule.ScriptTarget) };
    };
}
