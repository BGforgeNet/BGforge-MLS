/**
 * Lowers a parsed SSL syntax tree to the INT emitter's IR.
 *
 * Two passes. The first walks the top level in source order and collects every declaration, because the
 * name table is built in that order and its offsets are baked into the output. The second lowers each
 * procedure body against a scope built from that collection.
 *
 * Anything the lowering does not handle is refused rather than approximated: a wrong instruction
 * produces a script that misbehaves in-game, where a reported error is a gap someone can close. A
 * mistake in the SOURCE is collected and the walk continues, so one attempt finds all of them; a
 * disagreement between the grammar and this file throws, because there is no stand-in that would let
 * the walk carry on meaningfully.
 */

import { ENGINE_ENTRY_POINTS } from "./engine-procedures";
import type { Node as SyntaxNode, Tree } from "web-tree-sitter";
import {
    Expansions,
    type ArrayLiteralForm,
    type Desugarer,
    type ForeachForm,
    type ForForm,
    type Origin,
    POISON,
    type SwitchForm,
    type VarExpr,
} from "./desugar";
import { checkMessage, type CheckId } from "./checks";
import { checkDialogReplies, isDialogOption } from "./dialog-check";
import { engineFunction, type EngineFunction } from "./int/engine-functions";
import { numberLiteral } from "./int/limits";
import { Op } from "./int/opcodes";
import type {
    AssignOp,
    BinaryOp,
    Declaration,
    Expr,
    ProcedureDecl,
    Program,
    Stmt,
    UndefinedProcedure,
    VariableDecl,
} from "./int/ir";

export class LowerError extends Error {
    readonly line: number;
    readonly column: number;
    /** The complaint without the `line:column:` prefix, so an aggregate can be rebuilt from one of these. */
    readonly detail: string;
    /**
     * Every problem this lowering found, this one first.
     *
     * A caller that can only show one error shows this one and reads exactly as it did before lowering
     * learned to collect them; one that can show more reads the list. Nothing is emitted while the list
     * is non-empty, so collecting cannot change what a script compiles to - only how much of what is
     * wrong with it you learn per attempt.
     */
    readonly all: readonly LowerError[];

    /**
     * `at` is normally the node that is wrong. An aggregate passes a bare position instead: it has to
     * carry the FIRST error's location, and the tree those nodes came from is deleted as soon as the
     * compile unwinds, so holding one would outlive it.
     */
    constructor(detail: string, at: SyntaxNode | { line: number; column: number }, all: readonly LowerError[] = []) {
        const line = "startPosition" in at ? at.startPosition.row + 1 : at.line;
        const column = "startPosition" in at ? at.startPosition.column + 1 : at.column;
        super(`${line}:${column}: ${detail}`);
        this.name = "LowerError";
        this.line = line;
        this.column = column;
        this.detail = detail;
        this.all = all.length > 0 ? all : [this];
    }
}

/** How many complaints one lowering reports before it gives up collecting. */
const MAX_ERRORS = 100;

/** A node's position in the coordinates a diagnostic and a shared expansion both speak. */
function originOf(node: SyntaxNode): Origin {
    return { line: node.startPosition.row + 1, column: node.startPosition.column + 1 };
}

/**
 * The statement form of the same stand-in. An empty block emits nothing, so a reported statement leaves
 * no trace in the walk beyond having been counted.
 */
const POISON_STMT: Stmt = { kind: "block", body: [] };

/** Which game's engine vocabulary to resolve function names against. */
export interface LowerOptions {
    game?: 1 | 2;
    /**
     * Called for each warning as it is found: something worth telling the author that does not stop the
     * compile, so it cannot travel out with the error that never happened. Absent means nobody is
     * listening, and the checks that only exist to produce warnings are skipped.
     *
     * Structurally a `CompileDiagnostic`, spelled inline because the type belongs to the layer above.
     * Lowering itself never sets `file`; the field exists so the file layer can restate a warning found
     * in an included header against the header, through the same sink.
     */
    onWarning?: (warning: {
        file?: string;
        line: number;
        column: number;
        message: string;
        check?: CheckId;
        /** About the script as a whole: the file layer places it at the script's first line, not a header's. */
        wholeScript?: true;
    }) => void;
}

const BINARY_OPS = new Set<string>([
    "+",
    "-",
    "*",
    "/",
    "%",
    "^",
    "div",
    "==",
    "!=",
    "<=",
    ">=",
    "<",
    ">",
    "and",
    "or",
    "andalso",
    "orelse",
    "bwand",
    "bwor",
    "bwxor",
]);

const ASSIGN_OPS = new Set<string>(["=", ":=", "+=", "-=", "*=", "/="]);

/** The literal nodes a constant expression may end in. */
const LITERALS = new Set<string>(["number", "string", "char", "boolean"]);

/** The comparison operators, which take one comparison rather than a chain of them. */
const COMPARISONS = new Set<string>(["==", "!=", "<", ">", "<=", ">="]);

/**
 * Peels the `param_default` wrapper a parameter default's operand carries. The node stands for the
 * grammar's choice of what may follow the operator and spells nothing in the source, so leaving it in
 * place hides the literal behind it. A `param_default_group` is a real pair of parentheses and stays,
 * which is what keeps `-(7)` refused while `((-7))` is not. Everything else passes through, so a global
 * initialiser's operand - which has no wrapper - reaches the same check unchanged.
 */
function unwrapParamDefault(node: SyntaxNode | null): SyntaxNode | null {
    if (node?.type !== "param_default") return node;
    return node.namedChildren.find((child) => child && child.type !== "comment") ?? null;
}

/** Whether a node is a literal zero, in any spelling the language writes one. */
function isZeroLiteral(node: SyntaxNode): boolean {
    if (node.type === "paren_expr") {
        const inner = node.namedChildren.find((c) => c && c.type !== "comment");
        return inner ? isZeroLiteral(inner) : false;
    }
    if (node.type === "boolean") return node.text.toLowerCase() === "false";
    return node.type === "number" && numberLiteral(node.text).value === 0;
}

/** Process-control statements to their core opcode. `noop` is absent: it emits nothing at all. */
const PROCESS_OPCODES: Record<string, number> = {
    spawn: Op.SPAWN,
    callstart: Op.CALLSTART,
    exec: Op.EXEC,
    fork: Op.FORK,
    wait: Op.WAIT,
    cancel: Op.CANCEL,
    cancelall: Op.CANCELALL,
    exit: Op.EXIT,
    detach: Op.DETACH,
    startcritical: Op.STARTCRITICAL,
    endcritical: Op.ENDCRITICAL,
};

/**
 * The engine functions the optimiser may drop the call to when nothing reads the result.
 *
 * Five of them, which is what the reference treats as side-effect-free; everything else is assumed to do
 * something. Held as opcodes because that is what a lowered call carries.
 */
const PURE_LIB_OPCODES: ReadonlySet<number> = new Set(
    ["len_array", "atoi", "atof", "get_tile_fid", "modified_ini"]
        .map((name) => engineFunction(name)?.opcode)
        .filter((opcode): opcode is number => opcode !== undefined),
);

/** Builds an engine call, marking the few whose result is all they produce. */
function libCall(opcode: number, args: Expr[]): Expr {
    return { kind: "libCall", opcode, args, ...(PURE_LIB_OPCODES.has(opcode) ? { pure: true } : {}) };
}

/**
 * A procedure's locals, arguments first - the slot order the emitter and the engine both assume.
 *
 * Slots are handed out in the order declarations are ENCOUNTERED, generated `tmp.<n>` temporaries
 * included, and the index is baked into every fetch and store - so a pre-pass that hoisted declarations
 * to the top of a procedure would renumber every slot after the first `foreach` and change the output.
 */
interface Scope {
    slots: Map<string, number>;
}

class Lowering {
    private readonly game: 1 | 2;
    /** Procedure name to its index among real procedures, lowercased since names are case-insensitive. */
    private readonly procedures = new Map<string, number>();
    private readonly globals = new Map<string, number>();
    private readonly externals = new Map<string, string>();
    private readonly declarations: Declaration[] = [];
    /**
     * Names generated temporaries `tmp.<n>`. The counter runs across the whole compilation unit rather
     * than per procedure, and the dot keeps the name out of the user identifier space.
     */
    private tempCounter = 0;
    /** Declared parameter defaults per procedure index, used to pad a short call. */
    private readonly paramDefaults = new Map<number, (VariableDecl["initial"] | null)[]>();
    /** Where each procedure slot was first named, so an undefined one can be reported at its declaration. */
    private readonly declaredAt = new Map<number, SyntaxNode>();
    /** Lowercased names of the procedures defined so far in the first pass; a later import or export is refused. */
    private readonly definedNames = new Set<string>();
    /** Procedure slots declared `inline`, which may be called but never used as a value. */
    private readonly inlineProcedures = new Set<number>();
    /** Procedures declared `pure`, whose calls the optimiser may drop when nothing reads the result. */
    private readonly pureProcedures = new Set<number>();
    private readonly undefinedProcedures: UndefinedProcedure[] = [];
    /**
     * Enclosing loops. `break` emits a bare jump that consumes the exit address a loop left on the stack,
     * so outside one it jumps somewhere arbitrary rather than failing - the reference rejects it, and
     * accepting it silently would ship a script that misbehaves in-game.
     */
    private loopDepth = 0;
    private currentTarget: ProcedureDecl | null = null;

    private readonly onWarning: LowerOptions["onWarning"];

    constructor(options: LowerOptions) {
        this.game = options.game ?? 2;
        this.onWarning = options.onWarning;
    }

    /**
     * Records something the author should see that is not a reason to stop.
     *
     * Deliberately not deduplicated the way `report` is: a repeated warning is a repeated occurrence with
     * its own position, and one line per occurrence is what makes it navigable.
     */
    private warn(detail: string, at: SyntaxNode | { line: number; column: number }, check?: CheckId): void {
        if (!this.onWarning) return;
        const position =
            "startPosition" in at ? { line: at.startPosition.row + 1, column: at.startPosition.column + 1 } : at;
        this.onWarning({ ...position, message: detail, ...(check === undefined ? {} : { check }) });
    }

    /** Where each dialog option call was written, for the findings of the dialog check; filled only for a listener. */
    private readonly optionSites = new Map<Stmt | Expr, SyntaxNode>();

    /**
     * User errors found so far. A site that reports through here returns a stand-in and lets the walk
     * carry on, so one attempt finds everything wrong with a script rather than its first mistake.
     *
     * Only sites established as reachable by a CLEAN parse report this way. The rest still throw: they
     * fire when the grammar and this file disagree, which is a defect here rather than in the script, and
     * continuing past one would carry a poison value into code with no reason to expect it.
     */
    private readonly diagnostics: LowerError[] = [];
    /** Unresolved names already reported, so one misspelling used thirty times is one complaint. */
    private readonly reportedNames = new Set<string>();

    /** Records a user error and yields the stand-in that lets lowering continue. */
    private report(detail: string, node: SyntaxNode | Origin): Expr {
        const error = new LowerError(detail, node);
        if (this.diagnostics.length < MAX_ERRORS && !this.diagnostics.some((d) => d.message === error.message)) {
            this.diagnostics.push(error);
        }
        return POISON;
    }

    lower(root: SyntaxNode): Program {
        try {
            this.collect(root);
            this.lowerBodies(root);
        } catch (error) {
            // A site that still throws stops the walk, but it must not discard what was already found:
            // otherwise converting sites one at a time would make a script report FEWER problems than it
            // did before, depending on which mistake happened to come first.
            if (!(error instanceof LowerError) || this.diagnostics.length === 0) throw error;
            this.diagnostics.push(error);
        }
        const first = this.diagnostics[0];
        if (first) throw new LowerError(first.detail, { line: first.line, column: first.column }, this.diagnostics);
        // Only worth saying once the script is otherwise sound, and only to someone listening: the engine
        // enters a script only through the procedures it calls by name, so one with none of them compiles to
        // something nothing will ever run. The warning is about the script as a whole, not a line of it.
        if (this.onWarning && ![...ENGINE_ENTRY_POINTS].some((name) => this.procedures.has(name))) {
            this.onWarning({
                line: 1,
                column: 1,
                wholeScript: true,
                message: "no 'start' or other engine procedure: the engine has no entry point into this script",
            });
        }
        const program: Program = {
            declarations: this.declarations,
            // The sink is passed on only when there is one, so the escape scan is skipped rather than run
            // and discarded - which is what makes `-n` cheaper and not merely quieter.
            stringLiterals: collectStringLiterals(
                root,
                this.onWarning ? (message, node) => this.warn(message, node) : undefined,
            ),
            ...(hasShortCircuitPragma(root) ? { shortCircuit: true } : {}),
            ...(this.undefinedProcedures.length > 0 ? { undefinedProcedures: this.undefinedProcedures } : {}),
        };
        // Runs on the program as lowered, before the optimiser can drop or merge the calls it reasons about.
        if (this.onWarning) {
            for (const finding of checkDialogReplies(program)) {
                const site = this.optionSites.get(finding.node);
                this.warn(checkMessage(finding.check), site ?? { line: 1, column: 1 }, finding.check);
            }
        }
        return program;
    }

    /**
     * First pass: every declared name, in source order. A procedure may be forward-declared and then
     * defined; both mention the name, and only the first occurrence allocates its table slot.
     */
    private collect(root: SyntaxNode): void {
        for (const child of root.namedChildren) {
            if (!child) continue;
            switch (child.type) {
                // Each entry of `import procedure begin ... end` is a declaration under the block's linkage.
                case "procedure_forward_block": {
                    const linkage = child.childForFieldName("linkage");
                    for (const entry of child.namedChildren) {
                        if (entry?.type === "procedure_forward") this.collectProcedure(entry, linkage);
                    }
                    break;
                }
                case "procedure_forward":
                case "procedure":
                    this.collectProcedure(child, child.childForFieldName("linkage"));
                    break;
                case "variable_decl":
                    this.collectVariables(child, child.text.trimStart().toLowerCase().startsWith("import"));
                    break;
                case "export_decl":
                    this.collectExport(child);
                    break;
            }
        }
    }

    /**
     * Allocates a procedure's table slot on its first mention. `linkage` is the `import` or `export` keyword of
     * a declaration carrying one: it may follow a plain forward declaration and sets the table's flag, but an
     * imported procedure has no body here, so its parameters are the ones the table and its callers get.
     */
    private collectProcedure(node: SyntaxNode, linkage: SyntaxNode | null): void {
        const name = this.nameOf(node);
        const key = name.toLowerCase();
        this.checkModifiers(node);
        const known = this.procedures.has(key);
        if (known) this.checkRedeclaration(node, name);
        if (linkage && this.definedNames.has(key)) {
            this.report(`'${name}' is already defined; it cannot be ${linkage.text.toLowerCase()}ed`, node);
        }
        if (node.type === "procedure") this.definedNames.add(key);
        this.recordParameters(node);
        if (!known) {
            this.declaredAt.set(this.procedures.size, node);
            this.procedures.set(key, this.procedures.size);
            const modifier = node.childForFieldName("modifier")?.text.toLowerCase();
            if (modifier === "inline") this.inlineProcedures.add(this.procedures.size - 1);
            if (modifier === "pure") this.pureProcedures.add(this.procedures.size - 1);
            this.declarations.push({
                kind: "procedure",
                procedure: {
                    name,
                    args: [],
                    locals: [],
                    body: [],
                    ...(modifier === "pure" ? { pure: true } : {}),
                    ...(modifier === "inline" ? { inline: true } : {}),
                    ...(node.childForFieldName("critical") ? { critical: true } : {}),
                },
            });
        }
        if (!linkage) return;
        const index = this.procedures.get(key)!;
        const entry = this.declarations.filter((d) => d.kind === "procedure")[index];
        if (entry?.kind !== "procedure") throw new LowerError(`no table entry for '${name}'`, node);
        if (linkage.text.toLowerCase() === "import") {
            // The engine enters a script at its own `start`, so that one must have a body here.
            if (key === "start") this.report("'start' cannot be imported", node);
            entry.procedure.imported = true;
            entry.procedure.args = this.parameterNames(node);
        } else {
            entry.procedure.exported = true;
        }
    }

    private parameterNames(node: SyntaxNode): string[] {
        const params = node.childForFieldName("params");
        return (params?.namedChildren ?? []).filter((p) => p?.type === "param").map((p) => this.nameOf(p!));
    }

    /**
     * What a second declaration of the same procedure may say. The parameter list must match the first
     * one's length, and the defaults belong to the FIRST declaration alone - restating them on the
     * definition is refused rather than merged, so there is only ever one statement of what a call pads.
     */
    private checkRedeclaration(node: SyntaxNode, name: string): void {
        const params = node.childForFieldName("params");
        if (!params) return;
        const declared = params.namedChildren.filter((c): c is SyntaxNode => Boolean(c) && c.type === "param");
        const first = this.paramDefaults.get(this.procedures.get(name.toLowerCase()) ?? -1);
        if (first && declared.length !== first.length) {
            this.report(`'${name}' was declared with ${first.length} parameters`, params);
        }
        const withDefault = declared.find((param) => param.childForFieldName("default"));
        if (withDefault) {
            this.report(`'${name}' is already declared; its defaults belong to that declaration`, withDefault);
        }
    }

    /**
     * The modifier combinations the language refuses. `inline` is the awkward one: it pastes a body into
     * its caller, so there is no procedure left to schedule, to forward-declare, or to return from.
     */
    private checkModifiers(node: SyntaxNode): void {
        const modifier = node.childForFieldName("modifier")?.text.toLowerCase();
        const scheduled = node.childForFieldName("timed") ?? node.childForFieldName("condition");
        if (scheduled && (modifier === "pure" || modifier === "inline")) {
            this.report(`a timed or conditional procedure cannot be '${modifier}'`, scheduled);
        }
        if (modifier === "inline" && node.type === "procedure_forward") {
            this.report("an inline procedure cannot be forward-declared", node);
        }
    }

    /**
     * Parameter defaults are read from whichever declaration states them - a forward declaration and
     * the definition may each carry some - because a call supplying fewer arguments is padded with
     * them at the CALL SITE, so they must be known before any body is lowered.
     */
    private recordParameters(node: SyntaxNode): void {
        const params = node.childForFieldName("params");
        if (!params) return;
        const key = this.nameOf(node).toLowerCase();
        const index = this.procedures.get(key) ?? this.procedures.size;
        const existing = this.paramDefaults.get(index) ?? [];
        const defaults: (VariableDecl["initial"] | null)[] = [];
        let position = 0;
        // A call may only omit a TRAILING run of arguments, so once a parameter carries a default every
        // parameter after it must too - otherwise the call site cannot tell which one was left out.
        let optionalSeen = false;
        for (const param of params.namedChildren) {
            if (!param || param.type !== "param") continue;
            const declared = param.childForFieldName("default");
            if (declared) optionalSeen = true;
            // `existing` carries defaults a forward declaration stated; one there covers this position
            // too. Absent is `undefined` when nothing was declared and `null` when it was left blank.
            else if (optionalSeen && !existing[position]) {
                this.report("a parameter with a default cannot precede one without", param);
            }
            defaults.push(declared ? this.constantOf(declared) : (existing[position] ?? null));
            position++;
        }
        this.paramDefaults.set(index, defaults);
    }

    private collectVariables(node: SyntaxNode, imported: boolean): void {
        for (const init of node.namedChildren) {
            if (!init || init.type !== "var_init") continue;
            const name = this.nameOf(init);
            if (imported) {
                this.externals.set(name.toLowerCase(), name);
                this.declarations.push({ kind: "external", variable: this.variableOf(init) });
            } else {
                if (this.globals.has(name.toLowerCase())) {
                    // The second declaration is dropped and the first one's slot keeps its value, so the
                    // initialiser written here never runs - which is worth saying rather than obeying.
                    this.warn(`'${name}' is already declared; this declaration is ignored`, init);
                    continue;
                }
                this.globals.set(name.toLowerCase(), this.globals.size);
                this.declarations.push({ kind: "global", variable: this.variableOf(init) });
            }
        }
    }

    /**
     * `export variable g := 1;`, or a block of them, `export variable begin g := 1; h; end`. The single form
     * carries its name and value directly rather than wrapping a `var_init`, so this cannot share
     * `collectVariables`; the block's entries are `var_init`s.
     */
    private collectExport(node: SyntaxNode): void {
        const entries = node.childForFieldName("name")
            ? [node]
            : node.namedChildren.filter((c): c is SyntaxNode => c?.type === "var_init");
        for (const entry of entries) {
            const name = this.nameOf(entry);
            const value = entry.childForFieldName("value");
            this.externals.set(name.toLowerCase(), name);
            this.declarations.push({
                kind: "external",
                variable: {
                    name,
                    initial: value ? this.constantOf(value) : { kind: "int", value: 0 },
                    exported: true,
                },
            });
        }
    }

    private variableOf(init: SyntaxNode): VariableDecl {
        const name = this.nameOf(init);
        const size = init.childForFieldName("size");
        // Only a local may be declared as an array: the creation is a statement, and a global's
        // declaration has no procedure to run it in. Accepting it would give the slot no array at all.
        if (size) this.report("array declarations are only allowed on a local variable", size);
        const value = init.childForFieldName("value");
        return { name, initial: value ? this.constantOf(value) : { kind: "int", value: 0 } };
    }

    /**
     * A declared initial value is written into the program image rather than computed, so it must be a
     * literal. Anything else is a gap in the lowering, not something to approximate with zero.
     */
    private constantOf(node: SyntaxNode): VariableDecl["initial"] {
        switch (node.type) {
            // `param_default` is a wrapper around the actual literal node.
            case "param_default":
            case "paren_expr":
            case "param_default_group": {
                const inner = node.namedChildren.find((c) => c && c.type !== "comment");
                if (inner) return this.constantOf(inner);
                break;
            }
            case "number": {
                const literal = numberLiteral(node.text);
                if (literal.kind === "float") return literal;
                if (literal.problem) this.report(literal.problem, node);
                return { kind: "int", value: literal.value };
            }
            case "string":
                return { kind: "string", value: unquote(node.text) };
            case "char": {
                const value = charConstant(node);
                // The grammar accepts any single escape; only the ones in the table have a value.
                if (value === null) {
                    this.report(`unknown escape '${node.text.slice(1, -1)}' in a character constant`, node);
                    return { kind: "int", value: 0 };
                }
                return { kind: "int", value };
            }
            case "boolean":
                return { kind: "int", value: node.text.toLowerCase() === "true" ? 1 : 0 };
            case "param_default_unary":
            case "unary_expr": {
                const operand = unwrapParamDefault(node.childForFieldName("expr"));
                const op = node.childForFieldName("op")?.text.toLowerCase();
                // One operator, applied to a LITERAL. The language reads any parentheses before the
                // operator, so `((-7))` is a constant expression and `-(7)` is not one at all - and
                // neither is `- -7`, since what follows the operator must be the constant itself.
                if (operand && !LITERALS.has(operand.type)) break;
                if (operand && (op === "-" || op === "not" || op === "bwnot")) {
                    const inner = this.constantOf(operand);
                    // `not` and `bwnot` yield an integer whatever they are given: a float is truncated
                    // first, which is what the reference does with the same three operators here.
                    if (inner.kind === "int" || inner.kind === "float") {
                        const truncated = Math.trunc(inner.value);
                        if (op === "not") return { kind: "int", value: truncated === 0 ? 1 : 0 };
                        if (op === "bwnot") return { kind: "int", value: ~truncated };
                        return inner.kind === "int"
                            ? { kind: "int", value: -inner.value }
                            : { kind: "float", value: -inner.value };
                    }
                }
                break;
            }
        }
        this.report(`initial value must be a literal, got ${node.type}`, node);
        return { kind: "int", value: 0 };
    }

    /**
     * The initial value a LOCAL slot is born with. Only a bare literal qualifies, parentheses aside:
     * anything else - including a negated literal - is left as zero and assigned where the declaration
     * appears, which is what the reference does. Global scope differs and folds a negation into the
     * slot, so the two cannot share `constantOf`.
     */
    private literalOf(node: SyntaxNode): VariableDecl["initial"] | null {
        switch (node.type) {
            case "number":
            case "string":
            case "char":
            case "boolean":
                return this.constantOf(node);
            case "paren_expr": {
                const inner = node.namedChildren.find((c) => c && c.type !== "comment");
                return inner ? this.literalOf(inner) : null;
            }
        }
        return null;
    }

    private nameOf(node: SyntaxNode): string {
        const name = node.childForFieldName("name");
        if (!name) throw new LowerError(`${node.type} has no name`, node);
        return name.text;
    }

    /** Second pass: fill in each procedure's arguments, locals and body. */
    private lowerBodies(root: SyntaxNode): void {
        const byIndex = this.declarations.filter((d) => d.kind === "procedure");
        const defined = new Set<number>();
        for (const child of root.namedChildren) {
            if (!child || child.type !== "procedure") continue;
            const index = this.procedures.get(this.nameOf(child).toLowerCase());
            const entry = index === undefined ? undefined : byIndex[index];
            if (entry?.kind !== "procedure") continue;
            if (entry.procedure.imported) {
                this.report(`'${entry.procedure.name}' is imported; its body belongs to another script`, child);
                continue;
            }
            if (index !== undefined) defined.add(index);
            this.lowerProcedure(child, entry.procedure);
        }

        // A forward declaration allocates its slot with an empty body, so a name never defined would
        // otherwise emit a procedure that returns immediately - every call to it silently doing nothing.
        // Only an imported procedure is defined elsewhere, so any other declaration without a definition is a
        // defect in the source. Recorded rather than thrown here: the emitter is what refuses, and only
        // for the ones dead-code elimination has not already removed.
        for (const [index, node] of this.declaredAt) {
            if (defined.has(index)) continue;
            const entry = byIndex[index];
            if (entry?.kind === "procedure" && entry.procedure.imported) continue;
            this.undefinedProcedures.push({
                index,
                name: entry?.kind === "procedure" ? entry.procedure.name : "?",
                line: node.startPosition.row + 1,
                column: node.startPosition.column + 1,
            });
        }
    }

    private lowerProcedure(node: SyntaxNode, target: ProcedureDecl): void {
        const scope: Scope = { slots: new Map() };
        const params = node.childForFieldName("params");
        if (params) {
            for (const param of params.namedChildren) {
                if (!param || param.type !== "param") continue;
                const name = this.nameOf(param);
                scope.slots.set(name.toLowerCase(), scope.slots.size);
                target.args.push(name);
            }
        }

        // A procedure holds its statements as REPEATED `body` fields rather than one block child, so
        // `childForFieldName` would silently return only the first statement.
        const body = node.childrenForFieldName("body").filter((c): c is SyntaxNode => c !== null);

        // Slots are allocated during this walk, in source order, rather than in a hoisting pre-pass.
        // Generated temporaries are interleaved with declared locals in the reference, so collecting
        // declarations first would renumber every slot after a `foreach`.
        this.currentTarget = target;
        target.body = this.lowerEach(body, scope);
        this.currentTarget = null;

        const modifier = node.childForFieldName("modifier")?.text.toLowerCase();
        if (modifier === "pure") target.pure = true;
        if (modifier === "inline") target.inline = true;
        // A forward declaration and its definition may each carry the modifier; either one sets the bit.
        if (node.childForFieldName("critical")) target.critical = true;

        // `procedure foo in <n>` fires at a fixed time, so the operand goes in the procedure table and must
        // be a constant. The engine reads that field as an unsigned deadline, so a non-integer fires at once -
        // refusing where the reference does not is deliberate.
        const timed = node.childForFieldName("timed");
        if (timed) {
            const value = this.lowerExpression(timed, scope);
            if (value.kind === "int") target.timed = value.value;
            else this.report("a timed procedure's delay must be an integer", timed);
        }

        // `procedure foo when <expr>` compiles the guard as a separate code block the engine calls to
        // decide whether to run the body, so it is lowered outside the body's statement list.
        const condition = node.childForFieldName("condition");
        if (condition) target.conditional = this.lowerExpression(condition, scope);
    }

    /**
     * Allocates the next local slot. Its initial value is pushed at procedure entry, in slot order.
     *
     * `at` marks a declaration the AUTHOR wrote, which is the only kind that can be a redeclaration worth
     * warning about; the temporaries this class allocates reuse the mechanism with names of their own
     * making and must never trip it.
     */
    private declareLocal(
        scope: Scope,
        name: string,
        initial: VariableDecl["initial"],
        at?: SyntaxNode | Origin,
    ): VarExpr {
        const target = this.currentTarget;
        if (!target) throw new Error("local declared outside a procedure");
        const key = name.toLowerCase();
        const existing = scope.slots.get(key);
        if (existing !== undefined) {
            // The slot already exists and keeps whatever it holds, so this declaration's initial value is
            // never assigned - the same shape as a repeated global, one scope down.
            if (at) this.warn(`'${name}' is already declared in this procedure; this declaration is ignored`, at);
            return { kind: "var", scope: "local", index: existing, name };
        }
        const index = scope.slots.size;
        scope.slots.set(key, index);
        target.locals.push({ name, initial });
        return { kind: "var", scope: "local", index, name };
    }

    private newTemp(scope: Scope): VarExpr {
        return this.declareLocal(scope, `tmp.${this.tempCounter++}`, { kind: "int", value: 0 });
    }

    /**
     * The shared expansions, and this front end's side of their contract. One instance for the whole
     * lowering because it counts array-literal nesting across the operand thunks it hands back here;
     * the host is per-scope, which is the part an expansion cannot know.
     */
    private readonly expansions = new Expansions();

    private hostFor(scope: Scope): Desugarer {
        return {
            declareLocal: (name, initial, origin) => this.declareLocal(scope, name, initial, origin),
            newTemp: () => this.newTemp(scope),
            engineCall: (name, args, origin) => this.engineCall(origin, name, args),
            report: (message, origin) => this.report(message, origin),
        };
    }

    /** Lowers an explicit statement list, dropping the ones that emit nothing. */
    private lowerEach(nodes: SyntaxNode[], scope: Scope): Stmt[] {
        const out: Stmt[] = [];
        for (const node of nodes) {
            const statement = this.lowerStatement(node, scope);
            if (statement) out.push(statement);
        }
        return out;
    }

    private lowerStatements(node: SyntaxNode, scope: Scope): Stmt[] {
        return this.lowerEach(
            node.namedChildren.filter((c): c is SyntaxNode => c !== null),
            scope,
        );
    }

    private lowerStatement(node: SyntaxNode, scope: Scope): Stmt | null {
        switch (node.type) {
            case "comment":
            case "line_comment":
            case "empty_statement":
                return null;

            // The slot itself is created at procedure entry, so a declaration emits code only when its
            // initial value is not a literal the slot could hold directly.
            case "variable_decl":
                return this.lowerLocalDeclaration(node, scope);

            case "block":
                return { kind: "block", body: this.lowerStatements(node, scope) };

            case "if_stmt": {
                const cond = this.required(node, "cond", scope);
                const thenBranch = this.branch(node, "then", scope);
                const otherwise = node.childForFieldName("else");
                const result: Stmt = { kind: "if", cond, thenBranch };
                if (otherwise) return { ...result, elseBranch: this.lowerBranchNode(otherwise, scope) };
                return result;
            }

            case "while_stmt": {
                const cond = this.required(node, "cond", scope);
                return { kind: "while", cond, body: this.inLoop(() => this.branch(node, "body", scope)) };
            }

            case "for_stmt":
                return this.inLoop(() => this.lowerFor(node, scope));

            case "foreach_stmt":
                return this.inLoop(() => this.lowerForeach(node, scope));

            case "switch_stmt":
                return this.lowerSwitch(node, scope);

            case "return_stmt": {
                // An inline body is pasted into its caller, so a return in it would return from the
                // CALLER. The language refuses it rather than picking one of the two meanings.
                if (this.currentTarget?.inline) {
                    this.report("an inline procedure cannot return", node);
                    return null;
                }
                const value = node.namedChildren.find((c) => c && c.type !== "comment" && c.type !== "line_comment");
                // A bare `return;` returns zero rather than nothing: the language synthesises the value,
                // so it compiles to the same value-returning sequence as `return 0`.
                return {
                    kind: "return",
                    value: value ? this.lowerExpression(value, scope) : { kind: "int", value: 0 },
                };
            }

            case "process_stmt":
                return this.lowerProcessStatement(node, scope);

            case "break_stmt":
                this.requireLoop(node, "break");
                return { kind: "break" };

            case "continue_stmt":
                this.requireLoop(node, "continue");
                return { kind: "continue" };

            case "assignment":
                return this.lowerAssignment(node, scope);

            case "call_stmt":
                return this.lowerCallStatement(node, scope);

            case "expression_stmt": {
                const inner = node.namedChildren.find((c) => c && c.type !== "comment" && c.type !== "line_comment");
                if (!inner) return null;
                return this.lowerExpressionStatement(inner, scope);
            }

            // The only directive that survives preprocessing is `#pragma`, which is read off the whole
            // tree rather than from where it sits, and emits nothing here.
            case "preprocessor":
                return null;
        }
        throw new LowerError(`unsupported statement '${node.type}'`, node);
    }

    /** `for (init; cond; update) body`. The expansion, and what fixes its order, is in `desugar.ts`. */
    private lowerFor(node: SyntaxNode, scope: Scope): Stmt {
        const init = node.childForFieldName("init");
        const cond = node.childForFieldName("cond");
        const update = node.childForFieldName("update");
        const body = node.childForFieldName("body");
        const form: ForForm = {
            origin: originOf(node),
            init: init ? () => this.lowerForClause(init, scope) : null,
            cond: cond ? () => this.lowerExpression(cond, scope) : null,
            update: update ? () => this.lowerForClause(update, scope) : null,
            body: body ? () => this.lowerBranchNode(body, scope) : null,
        };
        return this.expansions.for(this.hostFor(scope), form);
    }

    /** `foreach v in arr do body`. The expansion, and what fixes its temporaries, is in `desugar.ts`. */
    private lowerForeach(node: SyntaxNode, scope: Scope): Stmt {
        const iter = node.childForFieldName("iter");
        if (!iter) throw new LowerError("foreach has no iterable", node);

        // The parenthesised form puts a lone variable in the `key` field, so the value is whichever of
        // the two is present last.
        const keyField = node.childForFieldName("key");
        const valueField = node.childForFieldName("value");
        const varField = node.childForFieldName("var");
        const valueName = valueField ?? varField ?? keyField;
        const keyName = valueField ? keyField : null;
        if (!valueName) throw new LowerError("foreach has no loop variable", node);

        const declares = node.children.some((c) => c?.type === "variable");
        const guard = node.childForFieldName("while_cond");
        const body = node.childForFieldName("body");
        const isVariable = iter.type === "identifier";
        const form: ForeachForm = {
            origin: originOf(node),
            declares: declares
                ? {
                      key: keyName ? { text: keyName.text, origin: originOf(keyName) } : null,
                      value: { text: valueName.text, origin: originOf(valueName) },
                  }
                : null,
            subject: {
                isVariable,
                get: () => (isVariable ? this.reference(iter, scope) : this.lowerExpression(iter, scope)),
            },
            key: keyName ? () => this.reference(keyName, scope) : null,
            value: () => this.reference(valueName, scope),
            guard: guard ? () => this.lowerExpression(guard, scope) : null,
            body: body ? () => this.lowerBranchNode(body, scope) : null,
        };
        return this.expansions.foreach(this.hostFor(scope), form);
    }

    /** `switch`. The if/else-if chain it becomes, and the order it is built in, are in `desugar.ts`. */
    private lowerSwitch(node: SyntaxNode, scope: Scope): Stmt {
        const value = node.childForFieldName("value");
        if (!value) throw new LowerError("switch has no subject", node);

        const clauses = node.namedChildren.filter((c): c is SyntaxNode => c?.type === "case_clause");
        const fallback = node.namedChildren.find((c): c is SyntaxNode => c?.type === "default_clause");
        const isVariable = value.type === "identifier";
        const form: SwitchForm = {
            origin: originOf(node),
            subject: {
                isVariable,
                get: () => (isVariable ? this.reference(value, scope) : this.lowerExpression(value, scope)),
            },
            cases: clauses.map((clause) => {
                const caseValue = clause.childForFieldName("value");
                if (!caseValue) throw new LowerError("case has no value", clause);
                return {
                    value: () => this.lowerExpression(caseValue, scope),
                    body: () => this.lowerClauseBody(clause, scope),
                };
            }),
            fallback: fallback ? () => this.lowerClauseBody(fallback, scope) : null,
        };
        return this.expansions.switch(this.hostFor(scope), form);
    }

    /**
     * A clause's statements are everything except its `value` field. The comparison is by node id:
     * each accessor call returns a fresh wrapper object, so identity comparison silently keeps the
     * value and then tries to lower it as a statement.
     */
    private lowerClauseBody(clause: SyntaxNode, scope: Scope): Stmt[] {
        const valueId = clause.childForFieldName("value")?.id;
        const body = clause.namedChildren.filter((c): c is SyntaxNode => c !== null && c.id !== valueId);
        return this.lowerEach(body, scope);
    }

    /** The init and update clauses carry their own node types, none of which end in a semicolon. */
    private lowerForClause(node: SyntaxNode, scope: Scope): Stmt | null {
        switch (node.type) {
            case "for_var_decl":
            case "for_init_assign": {
                const name = node.childForFieldName("name");
                const value = node.childForFieldName("value");
                if (!name || !value) throw new LowerError("malformed for clause", node);
                const literal = node.type === "for_var_decl" ? this.literalOf(value) : null;
                if (node.type === "for_var_decl") {
                    this.declareLocal(scope, name.text, literal ?? { kind: "int", value: 0 }, name);
                }
                // A declaring init follows the local-declaration rule: a literal is folded into the
                // slot at procedure entry, so no assignment is emitted here for it.
                if (literal !== null) return null;
                const target = this.reference(name, scope);
                if (target.kind !== "var") {
                    if (target !== POISON) this.report("for target must be a variable", name);
                    return null;
                }
                return { kind: "assign", target, op: "=", value: this.lowerExpression(value, scope) };
            }
            case "for_update_assign": {
                const left = node.childForFieldName("left");
                const right = node.childForFieldName("right");
                if (!left || !right) throw new LowerError("malformed for update", node);
                const target = this.lowerExpression(left, scope);
                if (target.kind !== "var") {
                    if (target !== POISON) this.report("for update target must be a variable", left);
                    return null;
                }
                const operator = node.children.find((c) => c && ASSIGN_OPS.has(c.text))?.text ?? "=";
                return {
                    kind: "assign",
                    target,
                    op: (operator === ":=" ? "=" : operator) as AssignOp,
                    value: this.lowerExpression(right, scope),
                };
            }
        }
        // `for (...; ...; i++)` - the update clause is the other place an increment appears.
        return this.incrementOf(node, scope) ?? { kind: "expr", expr: this.lowerExpression(node, scope) };
    }

    /**
     * A local declaration emits an assignment only for an initial value the slot could not hold - the
     * slot itself was already created, with zero, at procedure entry. One declaration can introduce
     * several variables, so this can yield more than one assignment.
     */
    private lowerLocalDeclaration(node: SyntaxNode, scope: Scope): Stmt | null {
        const assignments: Stmt[] = [];
        for (const init of node.namedChildren) {
            if (!init || init.type !== "var_init") continue;
            const name = init.childForFieldName("name");
            if (!name) throw new LowerError("var_init has no name", init);
            const value = init.childForFieldName("value");
            const size = init.childForFieldName("size");
            const literal = value ? this.literalOf(value) : ({ kind: "int", value: 0 } as const);
            const target = this.declareLocal(scope, name.text, literal ?? { kind: "int", value: 0 }, name);
            // `variable a[10]` declares a slot AND fills it: the declaration carries an assignment of a
            // fresh temp array. Flags default to 4 - the value the language uses when they are left out.
            if (size) {
                if (target.kind !== "var") throw new LowerError(`'${name.text}' is not a variable`, name);
                const flags = init.childForFieldName("flags");
                assignments.push({
                    kind: "assign",
                    target,
                    op: "=",
                    value: this.engineCall(init, "temp_array", [
                        this.lowerExpression(size, scope),
                        flags ? this.lowerExpression(flags, scope) : { kind: "int", value: 4 },
                    ]),
                });
                continue;
            }
            if (!value || literal !== null) continue;
            if (target.kind !== "var") throw new LowerError(`'${name.text}' is not a variable`, name);
            assignments.push({ kind: "assign", target, op: "=", value: this.lowerExpression(value, scope) });
        }
        if (assignments.length === 0) return null;
        return assignments.length === 1 ? (assignments[0] as Stmt) : { kind: "block", body: assignments };
    }

    private branch(node: SyntaxNode, field: string, scope: Scope): Stmt {
        const child = node.childForFieldName(field);
        if (!child) throw new LowerError(`${node.type} has no '${field}'`, node);
        return this.lowerBranchNode(child, scope);
    }

    private lowerBranchNode(node: SyntaxNode, scope: Scope): Stmt {
        return this.lowerStatement(node, scope) ?? { kind: "block", body: [] };
    }

    private required(node: SyntaxNode, field: string, scope: Scope): Expr {
        const child = node.childForFieldName(field);
        if (!child) throw new LowerError(`${node.type} has no '${field}'`, node);
        return this.lowerExpression(child, scope);
    }

    private lowerAssignment(node: SyntaxNode, scope: Scope): Stmt | null {
        const left = node.childForFieldName("left");
        const right = node.childForFieldName("right");
        if (!left || !right) throw new LowerError("malformed assignment", node);
        const operator = node.children.find((c) => c && ASSIGN_OPS.has(c.text))?.text ?? "=";
        const op = (operator === ":=" ? "=" : operator) as AssignOp;

        if (left.type === "subscript_expr" || left.type === "member_expr") {
            return this.elementAssignment(left, op, () => this.lowerExpression(right, scope), scope);
        }

        const target = this.lowerExpression(left, scope);
        // An already-reported target must not produce a second complaint: `nope := 1` for an undeclared
        // `nope` is one mistake, and "assignment target must be a variable" describes the stand-in rather
        // than anything the author wrote.
        if (target === POISON) return null;
        // A procedure's name reaches here, and the reference accepts it: it stores into the local frame at
        // an offset the frame does not reach, so the engine's write lands on whatever else is on its stack.
        if (target.kind !== "var") {
            this.report("assignment target must be a variable", left);
            return null;
        }
        return { kind: "assign", target, op, value: this.lowerExpression(right, scope) };
    }

    /**
     * Assigning into an array or map is a `set_array` call, not a store: the outermost `get_array` of
     * the access chain becomes a `set_array` with the value appended. `a[k]++` steps an element through
     * here too, which is why the value arrives as a thunk - it is produced at the point the reference
     * produces it, after any temporaries the index needed have been allocated.
     */
    private elementAssignment(left: SyntaxNode, op: AssignOp, value: () => Expr, scope: Scope): Stmt {
        {
            const node = left;
            const object = left.childForFieldName("object");
            const index =
                left.type === "subscript_expr" ? left.childForFieldName("index") : left.childForFieldName("member");
            if (!object || !index) throw new LowerError("malformed element assignment", left);
            let key: Expr =
                left.type === "subscript_expr"
                    ? this.lowerExpression(index, scope)
                    : { kind: "string", value: index.text };
            let container = this.lowerExpression(object, scope);
            const fn = engineFunction("set_array", this.game);
            if (!fn) throw new LowerError("engine function 'set_array' is unavailable", node);
            const popsResult = fn.popsResult ? { popsResult: true } : {};

            if (op === "=") {
                return {
                    kind: "libStmt",
                    opcode: fn.opcode,
                    args: [container, key, value()],
                    ...popsResult,
                };
            }

            // `a[k] += v` is `set_array(a, k, get_array(a, k) + v)`, so the container and the key are
            // each read twice. Re-emitting a literal or a variable fetch is free and observationally
            // identical, but any other expression would RUN twice - a call index would fire twice - so
            // it is evaluated once into a temporary and the temporary is what gets duplicated.
            const prelude: Stmt[] = [];
            const evaluateOnce = (expr: Expr): Expr => {
                if (expr.kind === "int" || expr.kind === "float" || expr.kind === "string" || expr.kind === "var") {
                    return expr;
                }
                const temp = this.newTemp(scope);
                if (temp.kind !== "var") throw new LowerError("temporary is not a variable", node);
                prelude.push({ kind: "assign", target: temp, op: "=", value: expr });
                return temp;
            };
            container = evaluateOnce(container);
            key = evaluateOnce(key);

            const get = engineFunction("get_array", this.game);
            if (!get) throw new LowerError("engine function 'get_array' is unavailable", node);
            const binaryOp = op.slice(0, -1) as BinaryOp;
            if (!BINARY_OPS.has(binaryOp)) throw new LowerError(`unsupported compound assignment '${op}'`, node);
            const updated: Expr = {
                kind: "binary",
                op: binaryOp,
                left: { kind: "libCall", opcode: get.opcode, args: [container, key] },
                right: value(),
            };
            const store: Stmt = {
                kind: "libStmt",
                opcode: fn.opcode,
                args: [container, key, updated],
                ...popsResult,
            };
            return prelude.length > 0 ? { kind: "block", body: [...prelude, store] } : store;
        }
    }

    /** `call foo(...)` invokes a procedure and discards its result. */
    private lowerCallStatement(node: SyntaxNode, scope: Scope): Stmt | null {
        const target = node.childForFieldName("target");
        if (!target) throw new LowerError("call has no target", node);
        const delay = node.childForFieldName("delay");
        const condition = node.childForFieldName("condition");
        if (delay || condition) {
            // The engine schedules the procedure instead of entering it, so a timed or conditional call takes
            // no arguments - `call foo(1) in 5` is a syntax the language accepts but cannot express.
            if (target.type === "call_expr") {
                this.report(`a ${delay ? "timed" : "conditional"} call cannot pass arguments`, node);
                return null;
            }
            // A string or variable target names the procedure at run time, as it does for a plain call.
            const callee = this.procedureRef(target, scope);
            if (callee === POISON || this.refusePureCallStatement(callee, target)) return null;
            if (condition) {
                return {
                    kind: "conditionalCallStmt",
                    target: callee,
                    condition: this.lowerExpression(condition, scope),
                };
            }
            return { kind: "timedCallStmt", target: callee, delay: this.lowerExpression(delay!, scope) };
        }
        if (target.type === "call_expr") {
            const { callee, args, checkArgCount } = this.callParts(target, scope);
            if (this.refusePureCallStatement(callee, target)) return null;
            return { kind: "callStmt", target: callee, args, ...(checkArgCount ? { checkArgCount } : {}) };
        }
        const callee = this.procedureRef(target, scope);
        if (callee.kind !== "procRef") return { kind: "callStmt", target: callee, args: [], checkArgCount: true };
        if (this.refusePureCallStatement(callee, target)) return null;
        return { kind: "callStmt", target: callee, args: this.padWithDefaults(callee.index, []) };
    }

    /**
     * A bare expression statement is either an engine function used for its effect or a procedure call
     * whose result is discarded; the two compile differently, so the callee decides.
     */
    private lowerExpressionStatement(node: SyntaxNode, scope: Scope): Stmt | null {
        const increment = this.incrementOf(node, scope);
        if (increment) return increment;

        // A bare literal as a statement (`0;`) emits nothing: statement position only generates code
        // for recognised statement forms, and a lone value is not one. Real scripts use it as a no-op
        // to give a conditional branch an empty body.
        if (this.literalOf(node) !== null) return null;
        if (node.type === "call_expr") {
            const callee = node.childForFieldName("func");
            if (callee?.type === "identifier") {
                const engine = engineFunction(callee.text.toLowerCase(), this.game);
                if (engine) {
                    const args = this.argumentsOf(node, scope, engine.procArgs);
                    this.checkEngineArity(callee.text, engine, args, node);
                    const base: Stmt = { kind: "libStmt", opcode: engine.opcode, args };
                    const statement: Stmt = engine.popsResult ? { ...base, popsResult: true } : base;
                    if (this.onWarning && isDialogOption(engine.opcode)) this.optionSites.set(statement, node);
                    return statement;
                }
            }
            // Only an ENGINE function may be called as a bare statement. A procedure needs `call`, which
            // is a statement of its own - writing it bare is an error in the language, so accepting it
            // here would compile a script the compiler a user actually builds with refuses.
            const name = callee?.text ?? "it";
            this.report(`'${name}' is not an engine function; write 'call ${name}(...)'`, node);
            return null;
        }
        // An engine function that takes nothing is written without parentheses: `refresh_pc_art;`. It is
        // a call, not a bare value, and real scripts use the form constantly.
        if (node.type === "identifier") {
            const engine = engineFunction(node.text.toLowerCase(), this.game);
            if (engine && (engine.args ?? 0) === 0) {
                const statement: Stmt = { kind: "libStmt", opcode: engine.opcode, args: [] };
                return engine.popsResult ? { ...statement, popsResult: true } : statement;
            }
        }
        // Everything else in statement position has to assign. A bare variable or expression is not a
        // statement, and quietly emitting a fetch-and-discard for it hides a typo rather than reporting it.
        this.report("assignment operator expected", node);
        return null;
    }

    /**
     * `x++` is compound assignment spelled differently, and is a statement rather than an expression -
     * it appears both on its own and as a `for` update clause, so both paths route through here.
     */
    private incrementOf(node: SyntaxNode, scope: Scope): Stmt | null {
        if (node.type !== "unary_expr") return null;
        const op = node.childForFieldName("op")?.text;
        if (op !== "++" && op !== "--") return null;
        const operand = node.childForFieldName("expr");
        if (!operand) throw new LowerError("malformed increment", node);
        const step: AssignOp = op === "++" ? "+=" : "-=";
        if (operand.type === "subscript_expr" || operand.type === "member_expr") {
            return this.elementAssignment(operand, step, () => ({ kind: "int", value: 1 }), scope);
        }
        const target = this.lowerExpression(operand, scope);
        // A reported statement still has to be one: `null` here means "not an increment at all", and the
        // two callers below would each go on to lower the operand a second time.
        if (target.kind !== "var") {
            if (target !== POISON) this.report("increment target must be a variable", operand);
            return POISON_STMT;
        }
        return { kind: "assign", target, op: step, value: { kind: "int", value: 1 } };
    }

    private callParts(node: SyntaxNode, scope: Scope): { callee: Expr; args: Expr[]; checkArgCount: boolean } {
        const func = node.childForFieldName("func");
        if (!func) throw new LowerError("call has no callee", node);
        const callee = this.procedureRef(func, scope);
        const args = this.argumentsOf(node, scope);
        if (callee.kind !== "procRef") {
            // The target is only known at run time, so the engine checks the argument count instead.
            return { callee, args, checkArgCount: true };
        }
        return { callee, args: this.padWithDefaults(callee.index, args), checkArgCount: false };
    }

    /**
     * A call may omit trailing arguments whose parameters declare a default; the default is supplied
     * at the CALL SITE. `call foo;` with no parentheses is the same call and pads identically.
     */
    private padWithDefaults(procedure: number, args: Expr[]): Expr[] {
        const defaults = this.paramDefaults.get(procedure) ?? [];
        const padded = [...args];
        for (let position = padded.length; position < defaults.length; position++) {
            const fallback = defaults[position];
            if (!fallback) break;
            padded.push(fallback);
        }
        return padded;
    }

    /**
     * `procArgs` marks argument positions that take a PROCEDURE rather than a value. A procedure named
     * there is passed by reference; the same name anywhere else calls it, so the position decides.
     */
    private argumentsOf(node: SyntaxNode, scope: Scope, procArgs = 0): Expr[] {
        // namedChildren[0] is the callee; comments can appear between arguments.
        const args = node.namedChildren
            .slice(1)
            .filter((c): c is SyntaxNode => Boolean(c) && c.type !== "comment" && c.type !== "line_comment");
        return args.map((argument, index) => {
            // A slot declared to take a procedure resolves procedures ahead of variables, the same
            // precedence `procedureRef` applies to a call target; a variable is used only where no
            // procedure carries the name.
            if ((procArgs & (1 << index)) !== 0 && argument.type === "identifier") {
                const procedure = this.procedures.get(argument.text.toLowerCase());
                if (procedure !== undefined) return { kind: "procRef", index: procedure };
            }
            return this.lowerExpression(argument, scope);
        });
    }

    /**
     * The target of a call. A named procedure is called by index; a VARIABLE holding a procedure is
     * fetched and resolved at run time, which is how a callback stored in a variable is invoked.
     *
     * Procedures are looked up BEFORE locals, the opposite order to `reference` - a name in call
     * position means the procedure even when a local shadows it, which is what makes a procedure whose
     * parameter carries its own name still recurse rather than call its argument.
     */
    private procedureRef(node: SyntaxNode, scope: Scope): Expr {
        // `"name"(args)` calls the procedure the STRING names, which the engine resolves at run time.
        if (node.type === "string") return this.constantOf(node);
        if (node.type !== "identifier") throw new LowerError(`cannot call a '${node.type}'`, node);
        const key = node.text.toLowerCase();
        const index = this.procedures.get(key);
        if (index !== undefined) return { kind: "procRef", index };
        const slot = scope.slots.get(key);
        if (slot !== undefined) return { kind: "var", scope: "local", index: slot, name: node.text };
        const global = this.globals.get(key);
        if (global !== undefined) return { kind: "var", scope: "global", index: global, name: node.text };
        const external = this.externals.get(key);
        if (external !== undefined) return { kind: "var", scope: "external", index: 0, name: external };
        if (this.reportedNames.has(key)) return POISON;
        this.reportedNames.add(key);
        return this.report(`unknown procedure '${node.text}'`, node);
    }

    /**
     * The process-control statements. `noop` is the one that emits nothing: it is a statement the
     * language accepts and the code generator drops, not an opcode.
     */
    private lowerProcessStatement(node: SyntaxNode, scope: Scope): Stmt | null {
        const op = node.childForFieldName("op")?.text.toLowerCase();
        if (!op) throw new LowerError("malformed process statement", node);
        if (op === "noop") return null;
        const opcode = PROCESS_OPCODES[op];
        if (opcode === undefined) throw new LowerError(`unsupported process statement '${op}'`, node);
        const argument = node.childForFieldName("arg");
        // `cancelall` writes its opcode twice; the emitter owns that, so one statement stays one node.
        if (!argument) return { kind: "opStmt", opcode, args: [] };
        // `cancel` names a procedure; everything else takes a value.
        if (op === "cancel") {
            const index = this.procedures.get(argument.text.toLowerCase());
            if (index === undefined) {
                this.report(`unknown procedure '${argument.text}'`, argument);
                return null;
            }
            return { kind: "opStmt", opcode, args: [{ kind: "procRef", index }] };
        }
        return { kind: "opStmt", opcode, args: [this.lowerExpression(argument, scope)] };
    }

    /** Lowers a loop's body with the loop counted, so a `break` inside it resolves. */
    private inLoop<T>(lower: () => T): T {
        this.loopDepth++;
        try {
            return lower();
        } finally {
            this.loopDepth--;
        }
    }

    private requireLoop(node: SyntaxNode, what: string): void {
        if (this.loopDepth === 0) this.report(`'${what}' outside a loop`, node);
    }

    private lowerExpression(node: SyntaxNode, scope: Scope): Expr {
        switch (node.type) {
            case "number":
            case "string":
            case "char":
            case "boolean":
                return this.constantOf(node);

            case "paren_expr": {
                const inner = node.namedChildren.find((c) => c && c.type !== "comment");
                if (!inner) throw new LowerError("empty parentheses", node);
                return this.lowerExpression(inner, scope);
            }

            case "identifier":
                return this.reference(node, scope);

            // `@Name` passes the procedure by NAME, not by index: the engine resolves the string at
            // run time. The name therefore also occupies a slot in the string table.
            case "proc_ref": {
                const name = node.namedChildren[0];
                if (!name) throw new LowerError("malformed procedure reference", node);
                const index = this.procedures.get(name.text.toLowerCase());
                if (index === undefined) return this.report(`unknown procedure '${name.text}'`, name);
                return { kind: "procRef", index, stringify: true };
            }

            case "unary_expr": {
                const operand = node.childForFieldName("expr");
                const op = node.childForFieldName("op")?.text?.toLowerCase();
                if (!operand || !op) throw new LowerError("malformed unary expression", node);
                if (op === "-") return { kind: "unary", op: "negate", operand: this.lowerExpression(operand, scope) };
                if (op === "not" || op === "bwnot" || op === "floor") {
                    return { kind: "unary", op, operand: this.lowerExpression(operand, scope) };
                }
                // `++` and `--` reach here from EXPRESSION position (`a := b++`), where the language has
                // no such form - as a statement they were taken by `incrementOf` before this point.
                return this.report(`unsupported unary operator '${op}'`, node);
            }

            case "binary_expr": {
                const left = node.childForFieldName("left");
                const right = node.childForFieldName("right");
                const op = node.childForFieldName("op")?.text?.toLowerCase();
                if (!left || !right || !op) throw new LowerError("malformed binary expression", node);
                // Every operator the grammar has is in BINARY_OPS; this catches one the grammar gains first.
                if (!BINARY_OPS.has(op)) return this.report(`unsupported operator '${op}'`, node);
                // A comparison takes one comparison, not a chain: the language reads a single
                // `<expr> <op> <expr>` and stops, so `a == b == c` is a syntax error there. Parenthesise
                // to compare a comparison - `(a == b) == c` is a different tree and is accepted.
                if (COMPARISONS.has(op)) {
                    for (const side of [left, right]) {
                        const inner = side.childForFieldName("op")?.text?.toLowerCase();
                        if (side.type === "binary_expr" && inner && COMPARISONS.has(inner)) {
                            return this.report("comparisons do not chain; parenthesise one of them", node);
                        }
                    }
                }
                // Dividing by a literal zero is refused rather than emitted, the same way the language
                // refuses it: the engine has no defined result for it.
                if ((op === "/" || op === "%" || op === "div") && isZeroLiteral(right)) {
                    return this.report("division by zero", right);
                }
                return {
                    kind: "binary",
                    op: op as BinaryOp,
                    left: this.lowerExpression(left, scope),
                    right: this.lowerExpression(right, scope),
                };
            }

            case "ternary_expr": {
                const whenTrue = node.childForFieldName("true_value");
                const cond = node.childForFieldName("cond");
                const whenFalse = node.childForFieldName("false_value");
                if (!whenTrue || !cond || !whenFalse) throw new LowerError("malformed conditional", node);
                return {
                    kind: "ternary",
                    cond: this.lowerExpression(cond, scope),
                    whenTrue: this.lowerExpression(whenTrue, scope),
                    whenFalse: this.lowerExpression(whenFalse, scope),
                };
            }

            // Both index and field access read through the same engine call; a field name is just a
            // string key, and chains nest one call inside the next.
            case "subscript_expr": {
                const object = node.childForFieldName("object");
                const index = node.childForFieldName("index");
                if (!object || !index) throw new LowerError("malformed subscript", node);
                return this.engineCall(node, "get_array", [
                    this.lowerExpression(object, scope),
                    this.lowerExpression(index, scope),
                ]);
            }

            case "member_expr": {
                const object = node.childForFieldName("object");
                const member = node.childForFieldName("member");
                if (!object || !member) throw new LowerError("malformed member access", node);
                return this.engineCall(node, "get_array", [
                    this.lowerExpression(object, scope),
                    { kind: "string", value: member.text },
                ]);
            }

            case "array_expr":
                return this.lowerArrayLiteral(node, scope, false);

            case "map_expr":
                return this.lowerArrayLiteral(node, scope, true);

            case "call_expr": {
                const func = node.childForFieldName("func");
                if (func?.type === "identifier") {
                    const engine = engineFunction(func.text.toLowerCase(), this.game);
                    if (engine) {
                        const args = this.argumentsOf(node, scope, engine.procArgs);
                        this.checkEngineArity(func.text, engine, args, node);
                        return this.refuseNoValue(func.text, engine, node) ?? libCall(engine.opcode, args);
                    }
                }
                const { callee, args, checkArgCount } = this.callParts(node, scope);
                return {
                    kind: "call",
                    target: callee,
                    args,
                    ...(checkArgCount ? { checkArgCount } : {}),
                    ...(this.callsPureProcedure(callee) ? { pure: true } : {}),
                };
            }
        }
        throw new LowerError(`unsupported expression '${node.type}'`, node);
    }

    /** An array or map literal. What it sums, and why nesting depth matters, are in `desugar.ts`. */
    private lowerArrayLiteral(node: SyntaxNode, scope: Scope, isMap: boolean): Expr {
        const entries: ArrayLiteralForm["entries"] = [];
        for (const child of node.namedChildren) {
            if (!child) continue;
            if (isMap) {
                if (child.type !== "map_entry") continue;
                const key = child.childForFieldName("key");
                const value = child.childForFieldName("value");
                if (!key || !value) throw new LowerError("malformed map entry", child);
                entries.push({
                    key: () => this.lowerExpression(key, scope),
                    value: () => this.lowerExpression(value, scope),
                });
            } else {
                if (child.type === "comment" || child.type === "line_comment") continue;
                entries.push({ key: null, value: () => this.lowerExpression(child, scope) });
            }
        }
        const form: ArrayLiteralForm = { origin: originOf(node), isMap, entries };
        return this.expansions.arrayLiteral(this.hostFor(scope), form);
    }

    /**
     * An engine function takes exactly the arguments its signature declares. The reference reads that
     * count while parsing the call and refuses any other number, so accepting one would emit a script
     * it will not build - and one the engine mis-runs, because the opcode pops a fixed number of values
     * whatever was pushed, so a short call takes whatever was underneath it and the stack never
     * rebalances. A compiled script written from such a source cannot even be read back.
     *
     * The few functions with no recorded count are not checked: the signature data does not describe
     * them, and refusing a call over a count that was never established is the same mistake inverted.
     */
    private checkEngineArity(name: string, engine: EngineFunction, args: Expr[], node: SyntaxNode): void {
        if (engine.args === undefined || args.length === engine.args) return;
        const expected = `${engine.args} argument${engine.args === 1 ? "" : "s"}`;
        this.report(`'${name}' takes ${expected}, not ${args.length}`, node);
    }

    /**
     * An engine function documented to return nothing pushes no result, so a value taken from it is whatever the
     * stack held. One with no established signature is not refused, as with its argument count.
     */
    private refuseNoValue(name: string, engine: EngineFunction, node: SyntaxNode): Expr | null {
        if (engine.args === undefined || engine.returns) return null;
        return this.report(`'${name}' returns no value`, node);
    }

    private engineCall(node: SyntaxNode | Origin, name: string, args: Expr[]): Expr {
        const fn = engineFunction(name, this.game);
        if (!fn) throw new LowerError(`engine function '${name}' is unavailable`, node);
        return libCall(fn.opcode, args);
    }

    /** Whether a lowered call target names a procedure declared `pure`. */
    private callsPureProcedure(callee: Expr): boolean {
        return callee.kind === "procRef" && this.pureProcedures.has(callee.index);
    }

    /**
     * A `pure` procedure is a function: it promises to have no side effects, which is what lets the
     * optimiser drop a call whose result nothing reads. `call` discards the result, so calling one that
     * way asks for exactly the effects it promised not to have - the language refuses it.
     */
    private refusePureCallStatement(callee: Expr, node: SyntaxNode): boolean {
        if (!this.callsPureProcedure(callee)) return false;
        this.report(`'${node.text}' is a pure procedure; use its value instead of 'call'`, node);
        return true;
    }

    /**
     * An `inline` procedure is pasted into its caller rather than called, so it has no value to yield and
     * cannot appear in an expression. Calling one as a statement is what the modifier is for.
     */
    private refuseInlineInExpression(index: number, node: SyntaxNode): Expr | null {
        if (!this.inlineProcedures.has(index)) return null;
        return this.report(`'${node.text}' is an inline procedure and has no value`, node);
    }

    /**
     * Resolves a bare identifier: locals shadow globals, which shadow shared variables, and a variable
     * of any scope shadows a procedure of the same name. `procedureRef` deliberately inverts that last
     * step, so `name(...)` calls the procedure while a bare `name` reads the variable.
     */
    private reference(node: SyntaxNode, scope: Scope): Expr {
        const key = node.text.toLowerCase();
        const slot = scope.slots.get(key);
        if (slot !== undefined) return { kind: "var", scope: "local", index: slot, name: node.text };
        const global = this.globals.get(key);
        if (global !== undefined) return { kind: "var", scope: "global", index: global, name: node.text };
        const external = this.externals.get(key);
        if (external !== undefined) return { kind: "var", scope: "external", index: 0, name: external };
        // An engine function with no arguments is written without parentheses. These are lexer
        // keywords, so they take precedence over a user name that happens to match.
        const engine = engineFunction(key, this.game);
        if (engine) return this.refuseNoValue(node.text, engine, node) ?? libCall(engine.opcode, []);
        // A bare procedure name in expression position CALLS it with no arguments rather than yielding
        // its index - `@name` is the spelling that yields the index.
        const procedure = this.procedures.get(key);
        if (procedure !== undefined) {
            return (
                this.refuseInlineInExpression(procedure, node) ?? {
                    kind: "call",
                    target: { kind: "procRef", index: procedure },
                    args: [],
                    ...(this.pureProcedures.has(procedure) ? { pure: true } : {}),
                }
            );
        }
        // Reported once per name rather than once per use: a misspelling used thirty times is one
        // mistake, and thirty copies of it would bury every other error in the script.
        if (this.reportedNames.has(key)) return POISON;
        this.reportedNames.add(key);
        return this.report(`unknown identifier '${node.text}'`, node);
    }
}

/**
 * Whether a `#pragma sce` appears anywhere in the source.
 *
 * The preprocessor passes a pragma through untouched because it is the compiler's to read, and this is
 * where it gets read. Position does not matter: it turns the operators on for the whole program, not
 * from the line down.
 */
function hasShortCircuitPragma(root: SyntaxNode): boolean {
    // Every node's text is a slice of the root's, so a source with no `#pragma sce` anywhere cannot hold a
    // node that starts with one - and almost none do. Without this the walk below crossed the parser
    // boundary once per node of every script compiled, to answer "no" for nearly all of them.
    if (!PRAGMA_SCE_ANYWHERE.test(root.text)) return false;
    const visit = (node: SyntaxNode): boolean => {
        if (node.type === "other_preprocessor" && /^#\s*pragma\s+sce\b/i.test(node.text)) return true;
        return node.namedChildren.some((child) => Boolean(child) && visit(child));
    };
    return visit(root);
}

/** The per-node test below, unanchored: what the source must contain for any node to be able to match. */
const PRAGMA_SCE_ANYWHERE = /#\s*pragma\s+sce\b/i;

/**
 * String constants in the order the source writes them, which is the order the table is built in.
 * A pre-order walk of the tree is exactly that order, since children are stored by position - unlike a
 * walk of the lowered IR, whose conditional stores its condition before the value written ahead of it.
 *
 * A field access contributes its member name, which becomes a string constant even though the source
 * never quotes it.
 *
 * `onWarning` rides along because this is already the one walk that visits every string exactly once, and
 * an unknown escape is worth reporting per occurrence rather than per distinct string.
 */
function collectStringLiterals(root: SyntaxNode, onWarning?: (message: string, node: SyntaxNode) => void): string[] {
    const out: string[] = [];
    const visit = (node: SyntaxNode): void => {
        if (node.type === "string") {
            if (onWarning) {
                for (const escape of unknownEscapes(node.text)) {
                    // The character is kept as itself, which is what the reference does - so this is a
                    // likely typo (a Windows path's `\p`), not a change in what the string holds.
                    onWarning(`unknown escape '\\${escape}' in a string; it stands for '${escape}'`, node);
                }
            }
            out.push(unquote(node.text));
        }
        const children = node.namedChildren;
        // `@Name` interns the procedure's name, though the source never quotes it.
        if (node.type === "proc_ref" && children[0]) out.push(children[0].text);
        const memberId = node.type === "member_expr" ? node.childForFieldName("member")?.id : undefined;
        for (const child of children) {
            if (!child) continue;
            if (memberId !== undefined && child.id === memberId) {
                out.push(child.text);
                continue;
            }
            visit(child);
        }
    };
    visit(root);
    return out;
}

/**
 * The reference compiler's escape table. `\v` yields a TAB there, not a vertical tab, and anything not
 * listed keeps its own character - both are that compiler's behaviour, so both are reproduced here.
 */
const ESCAPES: Record<string, string> = {
    a: "\u0007",
    b: "\b",
    f: "\f",
    n: "\n",
    r: "\r",
    t: "\t",
    v: "\t",
};

/**
 * The inner text of each quoted run, in source order; several may sit adjacently, and the grammar hands
 * those over as a single node. Scanned rather than matched because a regex for a quoted run restarts at
 * every quote it passes, which costs quadratic time on a long malformed literal.
 */
function* quotedRuns(text: string): Generator<string> {
    for (let i = 0; i < text.length; i++) {
        if (text[i] !== '"') continue;
        const start = i + 1;
        let end = start;
        while (end < text.length && text[end] !== '"') end += text[end] === "\\" ? 2 : 1;
        if (end >= text.length) return;
        yield text.slice(start, end);
        i = end;
    }
}

/**
 * Escapes that mean themselves rather than being unrecognised. `\\` and `"` decode to their own
 * character through the table's fallback, so they are spelled out here instead of silently qualifying.
 */
const SELF_ESCAPES = new Set(["\\", '"']);

/**
 * Decodes one string literal, or several written adjacently - the grammar hands those over as one node. A raw
 * literal (`@"..."`) keeps its backslashes, and so do the literals written after it, which the reference reads
 * in the same raw mode.
 */
function unquote(text: string): string {
    let out = "";
    for (const segment of quotedRuns(text)) {
        out += isRaw(text) ? segment : segment.replaceAll(/\\(.)/g, (_, char: string) => ESCAPES[char] ?? char);
    }
    return out;
}

function isRaw(text: string): boolean {
    return text.startsWith("@");
}

/**
 * The escapes in a string that no table entry covers, in source order, one per occurrence.
 *
 * Scans exactly what `unquote` decodes, so the two cannot disagree about what an escape is - a warning
 * about a character the decoder never treated as escaped would be worse than none.
 */
function unknownEscapes(text: string): string[] {
    const out: string[] = [];
    if (isRaw(text)) return out;
    for (const segment of quotedRuns(text)) {
        for (const [, char] of segment.matchAll(/\\(.)/g)) {
            if (char !== undefined && ESCAPES[char] === undefined && !SELF_ESCAPES.has(char)) out.push(char);
        }
    }
    return out;
}

/**
 * A character constant's integer value, or `null` for an escape outside the table - narrower than a
 * string's, where an unlisted escape keeps its own character. The octal form is accepted here and
 * nowhere else. The caller reports, since it holds the diagnostic sink.
 */
function charConstant(node: SyntaxNode): number | null {
    const body = node.text.slice(1, -1);
    if (!body.startsWith("\\")) return body.codePointAt(0) ?? 0;
    // `\0` then two or three octal digits. The leading zero is a marker rather than a digit, but it does
    // not change the value either way, so the whole run is parsed base 8.
    const octal = /^\\0[0-7]{2,3}$/.exec(body);
    if (octal) return Number.parseInt(body.slice(1), 8);
    const escaped = ESCAPES[body.slice(1)];
    if (escaped === undefined) return null;
    return escaped.codePointAt(0) ?? 0;
}

/** Lowers a parsed SSL tree to the emitter's IR. */
export function lowerProgram(tree: Tree, options: LowerOptions = {}): Program {
    return new Lowering(options).lower(tree.rootNode);
}
