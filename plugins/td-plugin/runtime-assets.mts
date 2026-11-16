/** Build-time embedding keeps the browser initializer independent of installed files. */
import { readFileSync } from "node:fs";
import ts from "typescript";

export function runtimeDefines(): Record<string, string> {
    const text = readFileSync(new URL("../../transpilers/td/src/td-runtime.d.ts", import.meta.url), "utf8");
    const source = ts.createSourceFile("td-runtime.d.ts", text, ts.ScriptTarget.ES2020, false, ts.ScriptKind.TS);
    const names = new Set<string>();
    for (const statement of source.statements) {
        if (
            ts.isFunctionDeclaration(statement) ||
            ts.isInterfaceDeclaration(statement) ||
            ts.isTypeAliasDeclaration(statement) ||
            ts.isClassDeclaration(statement) ||
            ts.isEnumDeclaration(statement)
        ) {
            if (statement.name) names.add(statement.name.text);
        } else if (ts.isVariableStatement(statement)) {
            for (const declaration of statement.declarationList.declarations) {
                if (ts.isIdentifier(declaration.name)) names.add(declaration.name.text);
            }
        }
    }
    return { TD_RUNTIME_TEXT: JSON.stringify(text), TD_RUNTIME_NAMES: JSON.stringify([...names]) };
}
