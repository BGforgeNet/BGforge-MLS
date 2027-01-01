/**
 * TypeScript Language Service Plugin for TD (.td) files.
 * - Injects td-runtime.d.ts so TD API functions are available without a tsconfig.
 * - Overrides compiler lib to exclude DOM types that clutter completions.
 * - Filters completions in .td files using a static blocklist of ES2020 lib names.
 * - Filters completions declared by the TD runtime out of non-.td files (e.g. .tbaf).
 *
 * Loaded by tsserver via contributes.typescriptServerPlugins in package.json
 * (VSCode) or via the TypeScript language server's plugin settings (other editors).
 */

import type ts from "typescript";
import { filterEsLibCompletions, filterTdRuntimeCompletions } from "./filter-completions";
import { isTdFile, overrideHost, resolveRuntimePath } from "./inject-runtime";

function init(modules: { typescript: typeof ts }): ts.server.PluginModule {
    const runtime = resolveRuntimePath();

    function create(info: ts.server.PluginCreateInfo): ts.LanguageService {
        if (!runtime.exists) {
            info.project?.projectService?.logger?.info(
                `[td-plugin] TD runtime not found at ${runtime.path}; .td completions will not include the TD API.`,
            );
            return info.languageService;
        }

        overrideHost(info.languageServiceHost, runtime.path, modules.typescript);

        // Filter completions per file type:
        // - .td files: blocklist -- hide ES lib names, keep keywords/members/locals by kind
        // - non-.td files: hide symbols declared only by the TD runtime in shared projects.
        const proxy = new Proxy(info.languageService, {
            get(target, prop, receiver) {
                if (prop === "getCompletionsAtPosition") {
                    const getCompletions: ts.LanguageService["getCompletionsAtPosition"] = (
                        fileName,
                        position,
                        options,
                        formattingSettings,
                    ) => {
                        const tdFile = isTdFile(fileName);
                        const runtimeFile = tdFile ? undefined : target.getProgram()?.getSourceFile(runtime.path);
                        const result = target.getCompletionsAtPosition(
                            fileName,
                            position,
                            runtimeFile ? { ...options, includeSymbol: true } : options,
                            formattingSettings,
                        );
                        if (!result) return result;

                        if (tdFile) {
                            return { ...result, entries: filterEsLibCompletions(result.entries) };
                        }

                        if (!runtimeFile) return result;

                        const entries = filterTdRuntimeCompletions(result.entries, runtimeFile);
                        // Completion symbols can reference cyclic data. Expose them only when requested.
                        return {
                            ...result,
                            entries: options?.includeSymbol
                                ? entries
                                : entries.map(({ symbol: _symbol, ...entry }) => entry),
                        };
                    };
                    return getCompletions;
                }
                return Reflect.get(target, prop, receiver);
            },
        });

        return proxy;
    }

    return { create };
}

export = init;
