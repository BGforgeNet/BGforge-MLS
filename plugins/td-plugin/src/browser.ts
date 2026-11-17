import type ts from "typescript";
import { tdProjectSettings } from "@bgforge/shared/td-project-settings";
import { filterEsLibCompletions, filterTdRuntimeCompletions } from "./filter-completions";

// Replaced at build time from the ambient declarations, including their top-level global names.
declare const TD_RUNTIME_TEXT: string;
declare const TD_RUNTIME_NAMES: readonly string[];
const runtimePath = "/__bgforge_td__/td-runtime.d.ts";

/** ESM initializer for TypeScript's browser language-service host. No disk or Node runtime is used. */
export default function init(modules: { typescript: typeof ts }): ts.server.PluginModule {
    const tsModule = modules.typescript;
    const snapshot = tsModule.ScriptSnapshot.fromString(TD_RUNTIME_TEXT);
    const names = new Set(TD_RUNTIME_NAMES);
    return {
        create(info) {
            const host = info.languageServiceHost;
            const getFiles = host.getScriptFileNames.bind(host);
            const getSettings = host.getCompilationSettings.bind(host);
            const getSnapshot = host.getScriptSnapshot.bind(host);
            const getVersion = host.getScriptVersion.bind(host);
            const fileExists = host.fileExists?.bind(host);
            const readFile = host.readFile?.bind(host);
            host.getScriptFileNames = () => {
                const files = getFiles();
                return files.some((file) => file.endsWith(".td")) && !files.includes(runtimePath)
                    ? [...files, runtimePath]
                    : files;
            };
            host.getCompilationSettings = () => {
                const settings = getSettings();
                return host.getScriptFileNames().some((file) => file.endsWith(".td"))
                    ? { ...settings, ...tdProjectSettings(tsModule.ScriptTarget) }
                    : settings;
            };
            host.getScriptSnapshot = (file) => (file === runtimePath ? snapshot : getSnapshot(file));
            host.getScriptVersion = (file) => (file === runtimePath ? "1" : getVersion(file));
            host.fileExists = (file) => file === runtimePath || (fileExists?.(file) ?? false);
            host.readFile = (file) => (file === runtimePath ? TD_RUNTIME_TEXT : readFile?.(file));
            return new Proxy(info.languageService, {
                get(target, property, receiver) {
                    if (property === "getCompletionsAtPosition") {
                        return (file: string, position: number, options: ts.GetCompletionsAtPositionOptions) => {
                            const result = target.getCompletionsAtPosition(file, position, options);
                            if (result === undefined) return result;
                            return {
                                ...result,
                                entries: file.endsWith(".td")
                                    ? filterEsLibCompletions(result.entries)
                                    : filterTdRuntimeCompletions(result.entries, names),
                            };
                        };
                    }
                    return Reflect.get(target, property, receiver);
                },
            });
        },
    };
}
