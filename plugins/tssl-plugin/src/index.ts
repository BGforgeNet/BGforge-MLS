/**
 * TypeScript Language Service Plugin for TSSL files.
 * - Suppresses TS6133 ("declared but never read") for engine procedure names.
 * - Warns when the compiler cannot determine whether a division uses integer or float operands.
 * - Injects hover documentation for engine procedures from YAML-generated data.
 *
 * Loaded by tsserver via contributes.typescriptServerPlugins in package.json
 * (VSCode) or via the TypeScript language server's plugin settings (other editors).
 *
 * Build dependency: the bundle inlines shared/data/fallout-ssl-engine-proc-docs.json, which
 * generate-data.sh regenerates from the YAML; build:ts-plugin reads the committed copy.
 */

import type ts from "typescript";
import { appendEngineProcDoc } from "./engine-proc-hover";
import { filterEngineProcedureDiagnostics, tsslDivisionWarnings } from "@bgforge/shared/tssl-diagnostics";

const TSSL_EXTENSION = ".tssl";

function isTsslFile(fileName: string): boolean {
    return fileName.endsWith(TSSL_EXTENSION);
}

function init({ typescript }: { typescript: typeof ts }): ts.server.PluginModule {
    function create(info: ts.server.PluginCreateInfo): ts.LanguageService {
        const proxy = new Proxy(info.languageService, {
            get(target, prop, receiver) {
                if (prop === "getSemanticDiagnostics") {
                    return (fileName: string) => {
                        const diagnostics = target.getSemanticDiagnostics(fileName);
                        if (!isTsslFile(fileName)) {
                            return diagnostics;
                        }
                        const filtered = filterEngineProcedureDiagnostics(diagnostics);
                        const program = target.getProgram();
                        const source = program?.getSourceFile(fileName);
                        if (program && source) {
                            filtered.push(...tsslDivisionWarnings(typescript, program.getTypeChecker(), source));
                        }
                        return filtered;
                    };
                }
                if (prop === "getSuggestionDiagnostics") {
                    return (fileName: string) => {
                        const diagnostics = target.getSuggestionDiagnostics(fileName);
                        if (!isTsslFile(fileName)) {
                            return diagnostics;
                        }
                        return filterEngineProcedureDiagnostics(diagnostics);
                    };
                }
                if (prop === "getQuickInfoAtPosition") {
                    return (fileName: string, position: number) => {
                        const quickInfo = target.getQuickInfoAtPosition(fileName, position);
                        if (!isTsslFile(fileName)) {
                            return quickInfo;
                        }
                        return appendEngineProcDoc(quickInfo, quickInfo?.displayParts);
                    };
                }
                return Reflect.get(target, prop, receiver);
            },
        });

        return proxy;
    }

    return { create };
}

export = init;
