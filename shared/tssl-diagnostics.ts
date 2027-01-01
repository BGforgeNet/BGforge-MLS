/**
 * Diagnostics shared by the TSSL TypeScript plugin and the tssl CLI's type check.
 */

import type ts from "typescript";

// Generated from server/data/fallout-ssl-base.yml by generate-data.sh; inlined by each consumer's bundler.
import engineProcedureNames from "./data/fallout-ssl-engine-procedures.json";

const ENGINE_PROCEDURES: ReadonlySet<string> = new Set(engineProcedureNames);

/** TS6133: '{0}' is declared but its value is never read. */
const TS6133_CODE = 6133;

/**
 * Matches the quoted identifier in a TS6133 message: 'name' or "name".
 * The pattern depends on TypeScript's diagnostic message wording, unchanged
 * from 5.x through the pinned 6.x but unversioned in the public API. The unit
 * tests exercise this regex against representative TS6133 message strings,
 * but those expected strings are hand-authored - a future TypeScript major
 * that rephrases TS6133 would slip past them and silently disable the
 * procedure-name suppression below. Re-verify the wording against the
 * installed compiler when bumping the `typescript` dep range.
 */
const TS6133_IDENTIFIER_RE = /^['"](\w+)['"]\s+is declared but/;

/**
 * Diagnostic shape compatible with TypeScript's ts.Diagnostic.
 * Only the fields we inspect are required.
 */
export interface DiagnosticLike {
    readonly code: number;
    readonly messageText: string | { readonly messageText: string };
}

/**
 * Extract the identifier name from a TS6133 diagnostic message.
 * Handles both plain string and DiagnosticMessageChain shapes.
 * @returns The identifier name, or undefined if the message doesn't match.
 */
export function extractIdentifierFromTS6133(
    messageText: string | { readonly messageText: string },
): string | undefined {
    const text = typeof messageText === "string" ? messageText : messageText.messageText;
    const match = TS6133_IDENTIFIER_RE.exec(text);
    return match?.[1];
}

/**
 * Filter out TS6133 diagnostics for Fallout engine procedure names.
 * Returns a new array (immutable -- does not modify the input).
 */
export function filterEngineProcedureDiagnostics<T extends DiagnosticLike>(diagnostics: readonly T[]): T[] {
    return diagnostics.filter((d) => {
        if (d.code !== TS6133_CODE) {
            return true;
        }
        const identifier = extractIdentifierFromTS6133(d.messageText);
        return identifier === undefined || !ENGINE_PROCEDURES.has(identifier);
    });
}

type NumericKind = "integer" | "float";

// The CLI supplies the TypeScript bundled by ts-morph, while the plugin receives its host's TypeScript.
type SyntaxApi = Pick<
    typeof ts,
    | "DiagnosticCategory"
    | "NodeFlags"
    | "SymbolFlags"
    | "SyntaxKind"
    | "forEachChild"
    | "getJSDocTags"
    | "isAsExpression"
    | "isBinaryExpression"
    | "isCallExpression"
    | "isEnumMember"
    | "isFunctionDeclaration"
    | "isIdentifier"
    | "isNonNullExpression"
    | "isNumericLiteral"
    | "isParenthesizedExpression"
    | "isPrefixUnaryExpression"
    | "isPropertyAccessExpression"
    | "isReturnStatement"
    | "isSatisfiesExpression"
    | "isTypeAssertionExpression"
    | "isVariableDeclaration"
    | "isVariableDeclarationList"
>;

type OperandChecker = Pick<
    ts.TypeChecker,
    "getAliasedSymbol" | "getConstantValue" | "getResolvedSignature" | "getSymbolAtLocation"
>;

/** TypeScript's `number` does not distinguish the two numeric types used by Fallout SSL. */
export function tsslDivisionWarnings(
    typescript: SyntaxApi,
    checker: OperandChecker,
    source: ts.SourceFile,
): ts.DiagnosticWithLocation[] {
    const kinds = new Map<ts.Expression, NumericKind | undefined>();
    const warnings: ts.DiagnosticWithLocation[] = [];
    const syntax = typescript.SyntaxKind;

    function hasTag(declaration: ts.Declaration, name: string): boolean {
        return typescript.getJSDocTags(declaration).some((tag) => tag.tagName.text === name);
    }

    function numericKind(node: ts.Expression): NumericKind | undefined {
        if (kinds.has(node)) return kinds.get(node);
        // A recursive inline helper or circular const chain cannot establish an operand type.
        kinds.set(node, undefined);
        const kind = classify(node);
        kinds.set(node, kind);
        return kind;
    }

    function classify(node: ts.Expression): NumericKind | undefined {
        if (typescript.isNumericLiteral(node)) {
            // The token spelling distinguishes 1.0 from 1. Hexadecimal digits can contain an e.
            const text = node.getText();
            return !/^0[xbo]/i.test(text) && /[.e]/i.test(text) ? "float" : "integer";
        }
        if (
            typescript.isParenthesizedExpression(node) ||
            typescript.isAsExpression(node) ||
            typescript.isTypeAssertionExpression(node) ||
            typescript.isSatisfiesExpression(node) ||
            typescript.isNonNullExpression(node)
        ) {
            return numericKind(node.expression);
        }
        if (typescript.isPrefixUnaryExpression(node)) {
            if (node.operator === syntax.TildeToken) return "integer";
            if (node.operator === syntax.PlusToken || node.operator === syntax.MinusToken) {
                return numericKind(node.operand);
            }
        }
        if (typescript.isIdentifier(node) || typescript.isPropertyAccessExpression(node)) {
            let symbol = checker.getSymbolAtLocation(node);
            if (symbol && symbol.flags & typescript.SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol);
            const declaration = symbol?.valueDeclaration;
            if (declaration && typescript.isEnumMember(declaration)) {
                const value = checker.getConstantValue(declaration);
                if (typeof value === "number") return Number.isInteger(value) ? "integer" : "float";
            }
            if (
                declaration &&
                typescript.isVariableDeclaration(declaration) &&
                typescript.isVariableDeclarationList(declaration.parent)
            ) {
                if (
                    declaration.parent.declarations.length === 1 &&
                    typescript.isIdentifier(declaration.name) &&
                    hasTag(declaration, "tsslInteger")
                ) {
                    return "integer";
                }
                if (declaration.parent.flags & typescript.NodeFlags.Const && declaration.initializer) {
                    return numericKind(declaration.initializer);
                }
            }
        }
        if (typescript.isCallExpression(node)) {
            const declaration = checker.getResolvedSignature(node)?.getDeclaration();
            if (!declaration || !typescript.isFunctionDeclaration(declaration)) return undefined;
            if (hasTag(declaration, "tsslInteger")) return "integer";
            if (!declaration.body && declaration.name?.text === "floor") return "integer";
            // Resolve the inline body itself so aliases and re-exports of folib's float work.
            const statements = declaration.body?.statements;
            const statement = statements?.[0];
            if (
                statements?.length === 1 &&
                statement &&
                typescript.isReturnStatement(statement) &&
                statement.expression &&
                hasTag(declaration, "inline")
            ) {
                return numericKind(statement.expression);
            }
        }
        if (typescript.isBinaryExpression(node)) {
            const operator = node.operatorToken.kind;
            if (
                operator === syntax.AmpersandToken ||
                operator === syntax.BarToken ||
                operator === syntax.CaretToken ||
                operator === syntax.PercentToken
            ) {
                return "integer";
            }
            if (operator === syntax.LessThanLessThanToken) {
                // TSSL emits multiplication by a power of two for a left shift.
                return numericKind(node.left);
            }
            if (
                operator === syntax.PlusToken ||
                operator === syntax.MinusToken ||
                operator === syntax.AsteriskToken ||
                operator === syntax.SlashToken
            ) {
                const left = numericKind(node.left);
                const right = numericKind(node.right);
                if (operator === syntax.PlusToken) {
                    // Addition can concatenate strings, and integer addition can promote on overflow.
                    return left && right && (left === "float" || right === "float") ? "float" : undefined;
                }
                if (left === "float" || right === "float") return "float";
                if (left === "integer" && right === "integer") return "integer";
            }
        }
        return undefined;
    }

    function visit(node: ts.Node): void {
        if (typescript.isBinaryExpression(node)) {
            const operator = node.operatorToken;
            if (operator.kind === syntax.SlashToken || operator.kind === syntax.SlashEqualsToken) {
                const left = numericKind(node.left);
                const right = numericKind(node.right);
                if ((left === undefined || right === undefined) && left !== "float" && right !== "float") {
                    warnings.push({
                        file: source,
                        start: operator.getStart(source),
                        length: operator.getWidth(source),
                        category: typescript.DiagnosticCategory.Warning,
                        code: 91001,
                        source: "tssl",
                        messageText:
                            "Division may truncate in Fallout SSL when both operands are integers. " +
                            "For fractional division, convert an operand with folib's float() or multiply it by 1.0 before dividing.",
                    });
                }
            }
        }
        typescript.forEachChild(node, visit);
    }

    visit(source);
    return warnings;
}
