import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import ts from "typescript";

const SRC = path.resolve(__dirname, "../src");

function tsFiles(dir: string): string[] {
    return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) return tsFiles(p);
        return e.name.endsWith(".ts") ? [p] : [];
    });
}

function usesHost(text: string): boolean {
    const source = ts.createSourceFile("boundary.ts", text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
    let found = false;
    function visit(node: ts.Node): void {
        if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
            const name = node.moduleSpecifier;
            if (name && ts.isStringLiteralLike(name) && /^(?:vscode|vscode-languageserver)/.test(name.text))
                found = true;
        }
        if (
            (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) &&
            ts.isIdentifier(node.expression) &&
            ["window", "document", "globalThis"].includes(node.expression.text)
        )
            found = true;
        ts.forEachChild(node, visit);
    }
    visit(source);
    return found;
}

describe("core boundary", () => {
    it("no src file imports vscode, vscode-languageserver, or a DOM lib", () => {
        const offenders: string[] = [];
        for (const file of tsFiles(SRC)) {
            const text = fs.readFileSync(file, "utf8");
            if (usesHost(text)) {
                offenders.push(path.relative(SRC, file));
            }
        }
        expect(offenders).toEqual([]);
    });
    it.each([
        ["// The opened document.\nconst text = 'window.location';", false],
        ["const value = node.document;", false],
        ["import type { Uri } from 'vscode';", true],
        ["document.querySelector('x');", true],
        ["window['location'];", true],
        ["globalThis.document;", true],
    ])("checks syntax rather than prose: %s", (source, expected) => {
        expect(usesHost(source)).toBe(expected);
    });
});
