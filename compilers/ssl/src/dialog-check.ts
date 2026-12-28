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
    return join(a, b);
}

function join(a: Flow, b: Flow): Flow {
    return {
        replied: a.replied && b.replied,
        pending: union(a.pending, b.pending),
        reported: (a.replied || a.reported) && (b.replied || b.reported),
    };
}

// Linear rather than an `includes` per element: a script adding thousands of options in one procedure
// would otherwise spend seconds here per compile, and the language server compiles on every edit.
function union(a: readonly EngineCallNode[], b: readonly EngineCallNode[]): readonly EngineCallNode[] {
    if (a === b || b.length === 0) return a;
    if (a.length === 0) return b;
    const seen = new Set(a);
    return [...a, ...b.filter((o) => !seen.has(o))];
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

    // A procedure called by index: the callee's replies count for the caller.
    const callProcedure = (target: number, flow: Flow): Flow => {
        walk.onCall?.(target, flow.replied);
        // A callee that sets a reply on every path discards the caller's pending options.
        if (walk.exitOf(target, false)) {
            reply(flow);
            return REPLIED;
        }
        return { ...flow, replied: walk.exitOf(target, flow.replied) };
    };

    // Arguments before the call they feed, as they run.
    const args = (list: readonly Expr[], flow: Flow): Flow => list.reduce((f, a) => expr(a, f), flow);

    const expr = (e: Expr, flow: Flow): Flow => {
        switch (e.kind) {
            case "libCall":
                return call(e, args(e.args, flow));
            case "call": {
                const f = args(e.args, flow);
                return e.target.kind === "procRef" ? callProcedure(e.target.index, f) : f;
            }
            case "unary":
                return expr(e.operand, flow);
            case "binary":
                return expr(e.right, expr(e.left, flow));
            // One of the two values runs, as with an `if`.
            case "ternary": {
                const c = expr(e.cond, flow);
                return join(expr(e.whenTrue, c), expr(e.whenFalse, c));
            }
            default:
                return flow;
        }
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
                const f = args(st.args, flow);
                return st.target.kind === "procRef" ? callProcedure(st.target.index, f) : f;
            }
            case "libStmt":
            case "opStmt":
                return call(st, args(st.args, flow));
            default:
                return flow;
        }
    };

    // The body runs first: its `return`s are what fill `exits`.
    const fallThrough = sequence(proc.body, { replied: entry, pending: [], reported: false });
    return meet(exits, fallThrough)?.replied;
}

/** Engine hook procedures, which the engine starts outside any dialog. */
function isHook(name: string): boolean {
    return /_p_proc$/i.test(name) || name.toLowerCase() === "start";
}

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

    // Each round that changes anything lowers at least one of the three states per procedure (entry, and
    // exit from either entry), which start optimistic and never rise, so it settles within one round per state.
    const maxRounds = 3 * procs.length + 2;
    for (let changed = true, round = 0; changed; round++) {
        if (round === maxRounds) throw new Error("dialog check: the procedure states did not settle");
        changed = false;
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
    }

    const findings: DialogFinding[] = [];
    const found = new Map<EngineCallNode, Set<CheckId>>();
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
                const checks = found.get(node) ?? new Set<CheckId>();
                if (checks.has(check)) return;
                checks.add(check);
                found.set(node, checks);
                findings.push({ check, procedure: p.name, node });
            },
        });
    }
    // An option a later reply clears is never shown, so that is the finding; its missing reply is moot.
    return findings.filter((f) => f.check !== "no-reply" || !found.get(f.node)?.has("lost-option"));
}
