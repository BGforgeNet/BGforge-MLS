/**
 * Dialog reply check: every path that adds a dialog option sets a reply first.
 *
 * The engine keeps the reply's program and runs the chosen option's procedure through it
 * (fallout2-ce `gameDialogSetMessageReply`, `_gdProcessChoice`). A node that adds options without
 * setting a reply leaves the previous reply in place: within one conversation that shows stale text,
 * and in the first node of a conversation it is the previous conversation's reply, whose program may
 * belong to another critter - choosing an option then runs a procedure index in the wrong script.
 * Setting a reply also clears the option list, so an option added before the reply on the same path
 * is discarded.
 *
 * The check runs on the lowered program, so macros are expanded and only the engine calls remain:
 * `gsay_reply` sets a reply, `giq_option` and `gsay_option` add options, `gsay_message` shows a reply
 * of its own and clears it afterwards. It is a must-analysis over each procedure's paths, with a
 * procedure's entry state the meet of every site that reaches it: a `call` passes the caller's state,
 * an option target and a hook procedure start without a reply.
 */

import { EngineOp } from "./int/opcodes-engine";
import type { Expr, Program, ProcedureDecl, Stmt } from "./int/ir";

type OptionCall = "giq_option" | "gsay_option";

interface AddedOption {
    call: OptionCall;
    args: Expr[];
}

/** What holds on the paths that reach a point. */
interface Flow {
    /** A reply is set on every path. */
    replied: boolean;
    /** Options added since the last reply on some path; a reply that follows discards them. */
    pending: readonly AddedOption[];
    /** Every path already reported an option without a reply; later options on it would repeat that. */
    reported: boolean;
}

export interface DialogFinding {
    procedure: string;
    /** The engine call that adds the option. */
    call: OptionCall;
    /** The option's message number when it is a constant. */
    messageId?: number;
    /** `no-reply`: no reply set on some path; `before-reply`: a later reply on the path discards it. */
    kind: "no-reply" | "before-reply";
}

const OPTION_CALLS: ReadonlyMap<number, { name: OptionCall; messageArg: number; procArg: number }> = new Map([
    [EngineOp.GIQ_OPTION, { name: "giq_option", messageArg: 2, procArg: 3 }],
    [EngineOp.GSAY_OPTION, { name: "gsay_option", messageArg: 1, procArg: 2 }],
]);

function procedures(program: Program): ProcedureDecl[] {
    return program.declarations.flatMap((d) => (d.kind === "procedure" ? [d.procedure] : []));
}

/** Calls that run in statement position or inside an expression, in evaluation order. */
function engineCalls(expr: Expr, out: Array<{ opcode: number; args: Expr[] }>): void {
    switch (expr.kind) {
        case "libCall":
            for (const a of expr.args) engineCalls(a, out);
            out.push({ opcode: expr.opcode, args: expr.args });
            return;
        case "call":
            for (const a of expr.args) engineCalls(a, out);
            return;
        case "unary":
            engineCalls(expr.operand, out);
            return;
        case "binary":
            engineCalls(expr.left, out);
            engineCalls(expr.right, out);
            return;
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
    onFinding?: (option: AddedOption, kind: DialogFinding["kind"]) => void;
    onReply?: () => void;
}

function meet(a: Flow | undefined, b: Flow | undefined): Flow | undefined {
    if (a === undefined) return b;
    if (b === undefined) return a;
    return {
        replied: a.replied && b.replied,
        pending: [...a.pending, ...b.pending.filter((o) => !a.pending.includes(o))],
        // Holds where each path either has a reply or already reported its lack.
        reported: (a.replied || a.reported) && (b.replied || b.reported),
    };
}

/** Path-sensitive pass over one procedure. Returns whether every exit has a reply, undefined when none exits. */
function walkBody(proc: ProcedureDecl, entry: boolean, walk: Walk, options: CheckOptions): boolean | undefined {
    let exits: Flow | undefined;

    const reply = (flow: Flow): void => {
        walk.onReply?.();
        for (const o of flow.pending) walk.onFinding?.(o, "before-reply");
    };

    const opcode = (op: number, args: Expr[], flow: Flow): Flow => {
        const spec = OPTION_CALLS.get(op);
        if (spec) {
            const target = args[spec.procArg];
            if (target?.kind === "procRef") walk.onOptionTarget?.(target.index);
            const option = { call: spec.name, args };
            if (!flow.replied && !flow.reported) walk.onFinding?.(option, "no-reply");
            return { replied: flow.replied, pending: [...flow.pending, option], reported: !flow.replied };
        }
        // The barter screen returns to the dialog under the reply that led to it, in this same script.
        if (op === EngineOp.GDIALOG_MOD_BARTER) return { ...flow, replied: true, reported: false };
        if (op === EngineOp.GSAY_REPLY) {
            reply(flow);
            return { replied: true, pending: [], reported: false };
        }
        // Shows its own reply at once and clears it afterwards (fallout2-ce `_gdialogSayMessage`).
        if (op === EngineOp.GSAY_MESSAGE) {
            reply(flow);
            return { replied: false, pending: [], reported: false };
        }
        return flow;
    };

    const expr = (e: Expr, flow: Flow): Flow => {
        const calls: Array<{ opcode: number; args: Expr[] }> = [];
        engineCalls(e, calls);
        let f = flow;
        for (const c of calls) f = opcode(c.opcode, c.args, f);
        return f;
    };

    const sequence = (body: readonly Stmt[], flow: Flow): Flow | undefined => {
        let f: Flow | undefined = flow;
        for (const inner of body) {
            if (f === undefined) break;
            f = stmt(inner, f);
        }
        return f;
    };

    // An `else if` chain whose every arm sets a reply is taken as covering every case when `exhaustiveChains`
    // is set: scripts chain on a value whose domain they know (`From_Node`, a drink type) and add no `else`.
    const ifStmt = (st: Extract<Stmt, { kind: "if" }>, flow: Flow, inChain: boolean): Flow | undefined => {
        const c = expr(st.cond, flow);
        const a = stmt(st.thenBranch, c);
        if (st.elseBranch?.kind === "if") return meet(a, ifStmt(st.elseBranch, c, true));
        if (st.elseBranch) return meet(a, stmt(st.elseBranch, c));
        if (inChain && options.exhaustiveChains && a?.replied) return meet(a, { ...c, replied: true });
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
                let f = flow;
                for (const a of st.args) f = expr(a, f);
                if (st.target.kind !== "procRef") return f;
                walk.onCall?.(st.target.index, f.replied);
                // A callee that sets a reply on every path discards the caller's pending options.
                if (walk.exitOf(st.target.index, false)) {
                    reply(f);
                    return { replied: true, pending: [], reported: false };
                }
                return { ...f, replied: walk.exitOf(st.target.index, f.replied) };
            }
            case "libStmt":
            case "opStmt": {
                let f = flow;
                for (const a of st.args) f = expr(a, f);
                return opcode(st.opcode, st.args, f);
            }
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

export interface CheckOptions {
    /** Take an `else if` chain whose arms all set a reply as exhaustive. */
    exhaustiveChains?: boolean;
}

export function checkDialogReplies(program: Program, options: CheckOptions = {}): DialogFinding[] {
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

    for (let round = 0; round < 100; round++) {
        let changed = false;
        const nextEntry = procs.map((p, i) => !isHook(p.name) && !optionTargets.has(i));
        for (const [i, p] of procs.entries()) {
            walkBody(
                p,
                entry[i]!,
                {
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
                },
                options,
            );
            const r = walkBody(p, true, { exitOf }, options);
            const u = walkBody(p, false, { exitOf }, options);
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
        walkBody(p, true, { exitOf, onReply: () => (replies = true) }, options);
        if (!replies && optionTargets.has(i) && !unrepliedCalls.has(i) && !isHook(p.name)) continue;
        const seen = new Map<Expr[], Set<DialogFinding["kind"]>>();
        walkBody(
            p,
            entry[i]!,
            {
                exitOf,
                onFinding: (option, kind) => {
                    const kinds = seen.get(option.args) ?? new Set();
                    if (kinds.has(kind)) return;
                    kinds.add(kind);
                    seen.set(option.args, kinds);
                    const spec = [...OPTION_CALLS.values()].find((o) => o.name === option.call)!;
                    const m = option.args[spec.messageArg];
                    findings.push({
                        procedure: p.name,
                        call: option.call,
                        kind,
                        ...(m?.kind === "int" ? { messageId: m.value } : {}),
                    });
                },
            },
            options,
        );
    }
    return findings;
}
