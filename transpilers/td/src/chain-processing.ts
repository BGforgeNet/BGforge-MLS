/**
 * TD chain processing - transforms TypeScript chain/interject function bodies
 * into TDChain entries and epilogues.
 *
 * Handles two syntax forms for chains:
 * - Old form: say(speaker, text) / say(text) for multisay
 * - New form: from(speaker) / fromWhen(speaker, cond) / say(text)
 */

import {
    type CallExpression,
    type FunctionDeclaration,
    type FunctionExpression,
    type IfStatement,
    type Statement,
    Node,
    SyntaxKind,
} from "ts-morph";
import { TDEpilogueType, TDConstructType, type TDChain, type TDChainEntry, type TDChainEpilogue } from "./types";
import type { Scope } from "../../common/compile-time-eval";
import { getBlockStatements } from "../../common/transpiler-utils";
import {
    actionsOf,
    blockScope,
    getCallArg,
    getCallArgs,
    isDeclarationOnly,
    nameOf,
    stateLabelOf,
    validateArgs,
} from "./parse-helpers";
import { TranspileError } from "../../common/transpile-error";
import { ENTRY, requiredTriggerOf, textOf } from "./expression-eval";
import { lineNumberOfNode } from "../../common/line-index";

/** TD say keyword constant */
const SAY_KEYWORD = "say";

/** The call an expression statement in a chain body makes; any other statement is refused. */
function chainCall(stmt: Statement): CallExpression {
    if (!stmt.isKind(SyntaxKind.ExpressionStatement)) {
        throw TranspileError.fromNode(stmt, `${stmt.getKindName()} is not supported in a chain body`);
    }
    const expr = stmt.getExpression();
    if (!Node.isCallExpression(expr)) {
        throw TranspileError.fromNode(stmt, `${expr.getKindName()} is not supported in a chain body`);
    }
    return expr;
}

function notAChainStatement(expr: CallExpression): TranspileError {
    return TranspileError.fromNode(expr, `'${expr.getExpression().getText()}()' is not a TD chain statement`);
}

/**
 * Transform a function to a CHAIN.
 * @param closure The scope the function's body reads names from.
 */
function transformFunctionToChain(
    func: FunctionDeclaration | FunctionExpression,
    closure: Scope,
    entryTrigger?: string,
): TDChain | null {
    const name = func.getName();
    if (!name) return null;

    const body = func.getBody()?.asKind(SyntaxKind.Block);
    if (!body) return null;

    // Get first speaker from first say(speaker, text)
    let filename = "";
    const entries: TDChainEntry[] = [];
    let currentEntry: TDChainEntry | null = null;
    let epilogue: TDChainEpilogue = { type: TDEpilogueType.Exit };

    const statements = body.getStatements();
    const scope = blockScope(closure, statements);
    for (const stmt of statements) {
        if (isDeclarationOnly(stmt)) continue;
        if (stmt.isKind(SyntaxKind.IfStatement)) {
            // Conditional in chain - push current entry first to preserve order
            if (currentEntry) {
                entries.push(currentEntry);
                currentEntry = null;
            }
            processChainIf(stmt, entries, scope);
            continue;
        }
        const expr = chainCall(stmt);
        const funcName = expr.getExpression().getText();
        const args = expr.getArguments();

        if (funcName === SAY_KEYWORD) {
            currentEntry = processSayInChain(args, expr, currentEntry, entries, scope);
            // Extract filename from first speaker
            if (!filename && currentEntry?.speaker) {
                filename = currentEntry.speaker;
            }
        } else if (funcName === "action") {
            // Action after current entry
            if (args.length === 0) {
                throw TranspileError.fromNode(expr, `action() requires at least 1 argument`);
            }
            if (!currentEntry) {
                throw TranspileError.fromNode(expr, `action() must come after a say() statement`);
            }
            currentEntry.action = actionsOf(getCallArgs(args, expr), scope);
        } else if (funcName === "exit") {
            epilogue = { type: TDEpilogueType.Exit };
        } else if (funcName === "goTo") {
            if (args.length < 1 || !args[0]) {
                throw TranspileError.fromNode(expr, `goTo() requires at least 1 argument`);
            }
            epilogue = {
                type: TDEpilogueType.End,
                filename,
                target: stateLabelOf(getCallArg(args, 0, expr), scope),
            };
        } else {
            throw notAChainStatement(expr);
        }
    }

    // Push final entry
    if (currentEntry) {
        entries.push(currentEntry);
    }

    return {
        type: TDConstructType.Chain,
        filename,
        label: name,
        trigger: entryTrigger,
        entries,
        epilogue,
    };
}

/**
 * Process say() call within chain context.
 * Handles say(speaker, text) vs say(text) multisay pattern.
 */
function processSayInChain(
    args: Node[],
    expr: CallExpression,
    currentEntry: TDChainEntry | null,
    entries: TDChainEntry[],
    scope: Scope,
    options?: { trigger?: string },
): TDChainEntry {
    if (args.length >= 2 && args[0] && args[1]) {
        // say(speaker, text) - new entry with speaker
        if (currentEntry) {
            entries.push(currentEntry);
        }
        const newEntry: TDChainEntry = {
            speaker: nameOf(getCallArg(args, 0, expr), scope, "a speaker"),
            texts: [textOf(getCallArg(args, 1, expr), scope)],
        };
        if (options?.trigger) {
            newEntry.trigger = options.trigger;
        }
        return newEntry;
    } else if (args.length >= 1 && args[0]) {
        // say(text) - multisay continuation
        if (!currentEntry) {
            throw TranspileError.fromNode(expr, `say(text) without speaker - must use say(speaker, text) first`);
        }
        currentEntry.texts.push(textOf(getCallArg(args, 0, expr), scope));
        return currentEntry;
    } else {
        throw TranspileError.fromNode(expr, `say() requires at least 1 argument`);
    }
}

/**
 * Process chain function body statements to extract entries.
 * Handles say(speaker, text), say(text) multisay, and conditionals.
 */
function processChainStatements(
    statements: Statement[],
    entries: TDChainEntry[],
    scope: Scope,
    options?: { trigger?: string },
): TDChainEntry | null {
    let currentEntry: TDChainEntry | null = null;
    for (const stmt of statements) {
        if (isDeclarationOnly(stmt)) continue;
        if (stmt.isKind(SyntaxKind.IfStatement)) {
            // Push current entry before processing conditional
            if (currentEntry) {
                entries.push(currentEntry);
                currentEntry = null;
            }
            processChainIf(stmt, entries, scope);
            continue;
        }
        const expr = chainCall(stmt);
        if (expr.getExpression().getText() !== SAY_KEYWORD) throw notAChainStatement(expr);
        currentEntry = processSayInChain(expr.getArguments(), expr, currentEntry, entries, scope, options);
    }

    return currentEntry;
}

/**
 * Process an if statement inside a chain (conditional text).
 */
function processChainIf(ifStmt: IfStatement, entries: TDChainEntry[], scope: Scope) {
    if (ifStmt.getElseStatement() !== undefined) {
        throw TranspileError.fromNode(ifStmt, "else is not supported in a chain body");
    }
    const trigger = requiredTriggerOf(ifStmt.getExpression(), scope, ENTRY);
    const thenStmts = getBlockStatements(ifStmt.getThenStatement());

    const conditionalEntry = processChainStatements(thenStmts, entries, blockScope(scope, thenStmts), {
        trigger,
    });

    // Push final conditional entry
    if (conditionalEntry) {
        entries.push(conditionalEntry);
    }
}

// =========================================================================
// New Chain Body Processing (from/fromWhen form)
// =========================================================================

/** Result of processing a chain body with from()/fromWhen() syntax. */
interface ChainBodyResult {
    entries: TDChainEntry[];
    epilogue: TDChainEpilogue;
}

/**
 * Process chain body using the new from()/fromWhen()/say() syntax.
 * Also supports the old say(speaker, text) syntax within the same body.
 *
 * New syntax:
 *   from("SPEAKER")            - switch to speaker
 *   fromWhen("SPEAKER", cond)  - switch to speaker with condition
 *   say(text)                  - add text to current speaker
 *   action(...)                - add action after current entry
 *   exit()                     - set epilogue to EXIT
 *   goTo(target)               - set epilogue to END
 */
function processChainBody(statements: Statement[], defaultFilename: string, scope: Scope): ChainBodyResult {
    const entries: TDChainEntry[] = [];
    let currentEntry: TDChainEntry | null = null;
    let currentSpeaker: string = defaultFilename;
    let epilogue: TDChainEpilogue = { type: TDEpilogueType.Exit };

    for (const stmt of statements) {
        if (isDeclarationOnly(stmt)) continue;
        const expr = chainCall(stmt);
        const funcName = expr.getExpression().getText();
        const args = expr.getArguments();

        switch (funcName) {
            case "from": {
                // from("SPEAKER") - switch speaker, no condition
                validateArgs("from", args, 1, lineNumberOfNode(expr));
                if (currentEntry) {
                    entries.push(currentEntry);
                }
                currentSpeaker = nameOf(getCallArg(args, 0, expr), scope, "a speaker");
                currentEntry = {
                    speaker: currentSpeaker,
                    texts: [],
                };
                break;
            }

            case "fromWhen": {
                // fromWhen("SPEAKER", condition) - switch speaker with condition
                validateArgs("fromWhen", args, 2, lineNumberOfNode(expr));
                if (currentEntry) {
                    entries.push(currentEntry);
                }
                currentSpeaker = nameOf(getCallArg(args, 0, expr), scope, "a speaker");
                const trigger = requiredTriggerOf(getCallArg(args, 1, expr), scope, ENTRY);
                currentEntry = {
                    speaker: currentSpeaker,
                    texts: [],
                    trigger,
                };
                break;
            }

            case SAY_KEYWORD: {
                if (args.length >= 2 && args[0] && args[1]) {
                    // say(speaker, text) - old form, still supported
                    currentEntry = processSayInChain(args, expr, currentEntry, entries, scope);
                    if (currentEntry?.speaker) {
                        currentSpeaker = currentEntry.speaker;
                    }
                } else if (args.length >= 1 && args[0]) {
                    // say(text) - add text to current entry
                    if (!currentEntry) {
                        // No from() yet - use default filename as speaker
                        currentEntry = {
                            speaker: currentSpeaker,
                            texts: [],
                        };
                    }
                    currentEntry.texts.push(textOf(getCallArg(args, 0, expr), scope));
                } else {
                    throw TranspileError.fromNode(expr, `say() requires at least 1 argument`);
                }
                break;
            }

            case "action": {
                if (args.length === 0) {
                    throw TranspileError.fromNode(expr, `action() requires at least 1 argument`);
                }
                if (!currentEntry) {
                    throw TranspileError.fromNode(expr, `action() must come after say()`);
                }
                currentEntry.action = actionsOf(getCallArgs(args, expr), scope);
                break;
            }

            case "exit":
                epilogue = { type: TDEpilogueType.Exit };
                break;

            case "goTo": {
                if (args.length < 1 || !args[0]) {
                    throw TranspileError.fromNode(expr, `goTo() requires at least 1 argument`);
                }
                epilogue = {
                    type: TDEpilogueType.End,
                    filename: defaultFilename,
                    target: stateLabelOf(getCallArg(args, 0, expr), scope),
                };
                break;
            }

            default:
                throw notAChainStatement(expr);
        }
    }

    // Push final entry
    if (currentEntry) {
        entries.push(currentEntry);
    }

    return { entries, epilogue };
}

export { transformFunctionToChain, processChainStatements, processChainBody };
