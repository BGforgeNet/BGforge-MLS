/**
 * `bgforge-ignore` comments: silencing one finding of a named check at one line.
 *
 *     // bgforge-ignore <check>[,<check>...] [--] <reason>
 *
 * A comment that shares its line with code applies to that line; one on a line of its own applies to the
 * next. A block comment spanning lines counts from its first line for code before it, and from its last
 * line otherwise. The line is the one the finding is reported on in source coordinates, so a finding inside a header
 * is silenced in the header. The reason is required, and `--` before it is optional.
 *
 * The directive itself can be wrong, which is reported rather than ignored, since a silent directive hides
 * exactly the findings it was not written for: a missing name or reason, an unknown name, and - in the
 * script being compiled - a name with no finding at its line. That last is not said of a header's
 * directive, because whether it silences anything depends on the script that includes the header.
 */

import { IGNORE_PREFIX, isCheckId, type CheckId } from "./checks";
import type { IgnoreComment } from "./preprocess";

export interface Warning {
    file?: string;
    line: number;
    column: number;
    message: string;
    check?: CheckId;
}

interface Directive {
    comment: IgnoreComment;
    /** The line it silences. */
    target: number;
    checks: CheckId[];
    used: Set<CheckId>;
    problems: string[];
}

function parse(comment: IgnoreComment): Directive {
    const rest = comment.body.trim().slice(IGNORE_PREFIX.length).trim();
    const names = /^\S*/.exec(rest)?.[0] ?? "";
    let reason = rest.slice(names.length).trim();
    if (reason.startsWith("--")) reason = reason.slice(2).trim();
    const directive: Directive = {
        comment,
        target: comment.codeBefore ? comment.line : comment.codeAfter ? comment.lastLine : comment.lastLine + 1,
        checks: [],
        used: new Set(),
        problems: [],
    };
    if (names === "" || names === "--") {
        directive.problems.push(`${IGNORE_PREFIX} needs a check name and a reason`);
        return directive;
    }
    for (const name of names.split(",")) {
        if (isCheckId(name)) directive.checks.push(name);
        else directive.problems.push(`${IGNORE_PREFIX}: unknown check '${name}'`);
    }
    if (reason === "") directive.problems.push(`${IGNORE_PREFIX} needs a reason after the check name`);
    return directive;
}

/**
 * Applies the directives of one compile to its warnings, which arrive in source coordinates. `finish`
 * reports the directives' own problems once every warning of the compile has been seen.
 */
export class IgnoreFilter {
    private readonly directives: Directive[];
    private readonly entry: string;
    private readonly sink: (warning: Warning) => void;

    constructor(comments: readonly IgnoreComment[], entry: string, sink: (warning: Warning) => void) {
        this.directives = comments.map((comment) => parse(comment));
        this.entry = entry;
        this.sink = sink;
    }

    warning(warning: Warning): void {
        const check = warning.check;
        if (check !== undefined) {
            const file = warning.file ?? this.entry;
            const directive = this.directives.find(
                (d) => d.comment.file === file && d.target === warning.line && d.checks.includes(check),
            );
            if (directive) {
                directive.used.add(check);
                return;
            }
        }
        this.sink(warning);
    }

    finish(): void {
        for (const d of this.directives) {
            const inEntry = d.comment.file === this.entry;
            const at = { ...(inEntry ? {} : { file: d.comment.file }), line: d.comment.line, column: d.comment.column };
            for (const problem of d.problems) this.sink({ ...at, message: problem });
            if (!inEntry) continue;
            for (const check of d.checks) {
                if (d.used.has(check)) continue;
                this.sink({ ...at, message: `${IGNORE_PREFIX}: no '${check}' finding on line ${d.target} to silence` });
            }
        }
    }
}
