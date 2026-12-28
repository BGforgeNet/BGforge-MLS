/**
 * Dialog reply check: every path that adds a dialog option sets a reply first.
 *
 * The engine keeps the reply's program and runs the chosen option's procedure through it
 * (fallout2-ce `gameDialogSetMessageReply`, `_gdProcessChoice`). A node that adds options without
 * setting a reply leaves the previous reply in place: within one conversation that shows stale text,
 * and in the first node of a conversation it is the previous conversation's reply, whose program may
 * belong to another critter - choosing an option then runs a procedure index in the wrong script
 * (`no-reply`). Setting a reply also clears the option list, so an option added before the reply on
 * the same path is discarded (`lost-option`).
 *
 * The check runs on the lowered program, so macros are expanded and only the engine calls remain:
 * `gsay_reply` sets a reply, `giq_option` and `gsay_option` add options, `gsay_message` shows a reply
 * of its own and clears it afterwards. It is a must-analysis over each procedure's paths, with a
 * procedure's entry state the meet of every site that reaches it: a `call` passes the caller's state,
 * an option target and a hook procedure start without a reply.
 *
 * Three shapes real scripts use on purpose are not findings, each measured against the Restoration
 * Project and Unofficial Patch trees, where together they remove nine in ten raw findings:
 * - an `else if` chain whose every arm sets a reply is taken as exhaustive - scripts chain on a value whose
 *   domain they know (`From_Node`, a drink type) and write no final `else`;
 * - `gdialog_mod_barter` returns to the dialog under the reply that led to it, in this same script;
 * - a node only options lead to, which never sets a reply, continues the previous one ("more options").
 */

import type { CheckId } from "./checks";
import { EngineOp } from "./int/opcodes-engine";
import type { Expr, Program, ProcedureDecl, Stmt } from "./int/ir";

/** The IR node of an engine call: a statement, or a call inside an expression. */
export type EngineCallNode = Extract<Stmt, { kind: "libStmt" | "opStmt" }> | Extract<Expr, { kind: "libCall" }>;

export interface DialogFinding {
    check: CheckId;
    procedure: string;
    /** The call that adds the option, which the caller maps to a source position. */
    node: EngineCallNode;
}

/** What holds on the paths that reach a point. */
interface Flow {
    /** A reply is set on every path. */
    replied: boolean;
    /** Options added since the last reply on some path; a reply that follows discards them. */
    pending: readonly EngineCallNode[];
    /** Each path has a reply or already reported its lack, so a later option would repeat the finding. */
    reported: boolean;
}

/** Argument index of the target procedure, per option opcode. */
const OPTION_TARGET_ARG: ReadonlyMap<number, number> = new Map([
    [EngineOp.GIQ_OPTION, 3],
    [EngineOp.GSAY_OPTION, 2],
]);

/** Whether an engine opcode adds a dialog option - the calls a finding can name. */
export function isDialogOption(opcode: number): boolean {
    return OPTION_TARGET_ARG.has(opcode);
}

function procedures(program: Program): ProcedureDecl[] {
    return program.declarations.flatMap((d) => (d.kind === "procedure" ? [d.procedure] : []));
}

/** Engine calls inside an expression, in evaluation order. */
function engineCalls(expr: Expr, out: EngineCallNode[]): void {
    switch (expr.kind) {
        case "libCall":
            for (const a of expr.args) engineCalls(a, out);
            out.push(expr);
            break;
        case "call":
            for (const a of expr.args) engineCalls(a, out);
            break;
        case "unary":
            engineCalls(expr.operand, out);
            break;
        case "binary":
            engineCalls(expr.left, out);
            engineCalls(expr.right, out);
            break;
        case "ternary":
            engineCalls(expr.cond, out);
            engineCalls(expr.whenTrue, out);
            engineCalls(expr.whenFalse, out);
            break;
        default:
            break;
    }
}

interface Walk {
    onCall?: (target: number, replied: boolean) => void;
    onOptionTarget?: (target: number) => void;
    /** Whether a reply is set on every path out of a called procedure, for its entry state. */
    exitOf: (target: number, replied: boolean) => boolean;
    onFinding?: (node: EngineCallNode, check: CheckId) => void;
    onReply?: () => void;
}

function meet(a: Flow | undefined, b: Flow | undefined): Flow | undefined {
    if (a === undefined) return b;
    if (b === undefined) return a;
    return {
        replied: a.replied && b.replied,
        pending: [...a.pending, ...b.pending.filter((o) => !a.pending.includes(o))],
        reported: (a.replied || a.reported) && (b.replied || b.reported),
    };
}

const REPLIED: Flow = { replied: true, pending: [], reported: false };

/** Path-sensitive pass over one procedure. Returns whether every exit has a reply; undefined when none exits. */
function walkBody(proc: ProcedureDecl, entry: boolean, walk: Walk): boolean | undefined {
    let exits: Flow | undefined;

    const reply = (flow: Flow): void => {
        walk.onReply?.();
        for (const o of flow.pending) walk.onFinding?.(o, "lost-option");
    };

    const call = (node: EngineCallNode, flow: Flow): Flow => {
        const targetArg = OPTION_TARGET_ARG.get(node.opcode);
        if (targetArg !== undefined) {
            const target = node.args[targetArg];
            if (target?.kind === "procRef") walk.onOptionTarget?.(target.index);
            if (!flow.replied && !flow.reported) walk.onFinding?.(node, "no-reply");
            return { replied: flow.replied, pending: [...flow.pending, node], reported: !flow.replied };
        }
        switch (node.opcode) {
            // The barter screen returns to the dialog under the reply that led to it, in this same script.
            case EngineOp.GDIALOG_MOD_BARTER:
                return { ...flow, replied: true, reported: false };
            case EngineOp.GSAY_REPLY:
                reply(flow);
                return REPLIED;
            // Shows its own reply at once and clears it afterwards (fallout2-ce `_gdialogSayMessage`).
            case EngineOp.GSAY_MESSAGE:
                reply(flow);
                return { replied: false, pending: [], reported: false };
            default:
                return flow;
        }
    };

    const expr = (e: Expr, flow: Flow): Flow => {
        const calls: EngineCallNode[] = [];
        engineCalls(e, calls);
        return calls.reduce((f, c) => call(c, f), flow);
    };

    const sequence = (body: readonly Stmt[], flow: Flow): Flow | undefined => {
        let f: Flow | undefined = flow;
        for (const inner of body) {
            if (f === undefined) break;
            f = stmt(inner, f);
        }
        return f;
    };

    // An `else if` chain whose every arm sets a reply covers every case (see the module comment).
    const ifStmt = (st: Extract<Stmt, { kind: "if" }>, flow: Flow, inChain: boolean): Flow | undefined => {
        const c = expr(st.cond, flow);
        const a = stmt(st.thenBranch, c);
        if (st.elseBranch?.kind === "if") return meet(a, ifStmt(st.elseBranch, c, true));
        if (st.elseBranch) return meet(a, stmt(st.elseBranch, c));
        if (inChain && a?.replied) return meet(a, { ...c, replied: true });
        return meet(a, c);
    };

    // The flow after `st`, or undefined when no path falls through.
    const stmt = (st: Stmt, flow: Flow): Flow | undefined => {
        switch (st.kind) {
            case "block":
                return sequence(st.body, flow);
            case "expr":
                return expr(st.expr, flow);
            case "assign":
                return expr(st.value, flow);
            case "if":
                return ifStmt(st, flow, false);
            case "while": {
                const c = expr(st.cond, flow);
                return meet(c, stmt(st.body, c));
            }
            case "return":
                exits = meet(exits, st.value ? expr(st.value, flow) : flow);
                return undefined;
            case "callStmt": {
                const f = st.args.reduce((acc, a) => expr(a, acc), flow);
                if (st.target.kind !== "procRef") return f;
                walk.onCall?.(st.target.index, f.replied);
                // A callee that sets a reply on every path discards the caller's pending options.
                if (walk.exitOf(st.target.index, false)) {
                    reply(f);
                    return REPLIED;
                }
                return { ...f, replied: walk.exitOf(st.target.index, f.replied) };
            }
            case "libStmt":
            case "opStmt":
                return call(
                    st,
                    st.args.reduce((acc, a) => expr(a, acc), flow),
                );
            default:
                return flow;
        }
    };

    return meet(exits, sequence(proc.body, { replied: entry, pending: [], reported: false }))?.replied;
}

/** Engine hook procedures, which the engine starts outside any dialog. */
function isHook(name: string): boolean {
    return /_p_proc$/i.test(name) || name.toLowerCase() === "start";
}

/** Bound on the fixpoint; each round can only lower an entry or exit state, so it settles well before this. */
const MAX_ROUNDS = 100;

export function checkDialogReplies(program: Program): DialogFinding[] {
    const procs = procedures(program);
    // Optimistic start for a must-analysis: every entry and exit has a reply until a site says otherwise.
    const entry: boolean[] = procs.map((p) => !isHook(p.name));
    const exitReplied: Array<boolean | undefined> = procs.map(() => true);
    const exitUnreplied: Array<boolean | undefined> = procs.map(() => true);
    const optionTargets = new Set<number>();
    const unrepliedCalls = new Set<number>();
    const referenced = new Set<number>();

    // A callee with no exit never returns; keep the caller's state so its tail is still checked.
    const exitOf = (target: number, replied: boolean): boolean =>
        (replied ? exitReplied[target] : exitUnreplied[target]) ?? replied;

    for (let round = 0; round < MAX_ROUNDS; round++) {
        let changed = false;
        const nextEntry = procs.map((p, i) => !isHook(p.name) && !optionTargets.has(i));
        for (const [i, p] of procs.entries()) {
            walkBody(p, entry[i]!, {
                exitOf,
                onCall: (t, replied) => {
                    referenced.add(t);
                    if (!replied) {
                        nextEntry[t] = false;
                        unrepliedCalls.add(t);
                    }
                },
                onOptionTarget: (t) => {
                    referenced.add(t);
                    optionTargets.add(t);
                    nextEntry[t] = false;
                },
            });
            const r = walkBody(p, true, { exitOf });
            const u = walkBody(p, false, { exitOf });
            if (r !== exitReplied[i] || u !== exitUnreplied[i]) {
                exitReplied[i] = r;
                exitUnreplied[i] = u;
                changed = true;
            }
        }
        for (const i of procs.keys()) {
            // A procedure no site reaches is checked as an entry point.
            const e = referenced.has(i) ? nextEntry[i]! : false;
            if (e !== entry[i]) {
                entry[i] = e;
                changed = true;
            }
        }
        if (!changed) break;
    }

    const findings: DialogFinding[] = [];
    for (const [i, p] of procs.entries()) {
        // A node only options lead to that never sets a reply continues the previous one on purpose
        // ("more options" menus): the reply and its program are this script's own.
        let replies = false;
        walkBody(p, true, { exitOf, onReply: () => (replies = true) });
        if (!replies && optionTargets.has(i) && !unrepliedCalls.has(i) && !isHook(p.name)) continue;
        walkBody(p, entry[i]!, {
            exitOf,
            onFinding: (node, check) => {
                // One node can be reached on several paths; it is one finding per check.
                if (findings.some((f) => f.node === node && f.check === check)) return;
                findings.push({ check, procedure: p.name, node });
            },
        });
    }
    // An option a later reply clears is never shown, so that is the finding; its missing reply is moot.
    return findings.filter(
        (f) => f.check !== "no-reply" || !findings.some((o) => o.node === f.node && o.check === "lost-option"),
    );
}
