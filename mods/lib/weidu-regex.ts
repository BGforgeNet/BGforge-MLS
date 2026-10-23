/**
 * WeiDU's regular expressions are OCaml `Str` expressions, and WeiDU's patch operations match them in ways a mod
 * port has to reproduce exactly: `STRING_MATCHES_REGEXP` anchors at the start but not at the end, `REPLACE_EVALUATE`
 * resumes its search after the replacement template's length, `Str` replacement templates read `\N` group
 * references. This module translates the `Str` syntax to a JavaScript `RegExp` and implements those operations.
 *
 * `Str` syntax: `.` any character but newline; `*`, `+`, `?` postfix; `[...]` sets (`^` first complements, `]`
 * first is literal, ranges with `-`); `^` and `$` at line start and end (string ends and next to `\n`); `\|`
 * alternation; `\(`, `\)` groups; `\b` word boundary; a backslash before one of `$^\.*+?[]` makes it literal.
 * Case folding is ASCII-only, as `Str.regexp_case_fold` folds. Back-references and other escapes are refused rather
 * than guessed.
 */

const SPECIAL = new Set(["$", "^", "\\", ".", "*", "+", "?", "[", "]"]);

function hex(code: number): string {
    return `\\x${code.toString(16).padStart(2, "0")}`;
}

/** The other ASCII case of a letter, or undefined. */
function otherCase(code: number): number | undefined {
    if (code >= 0x41 && code <= 0x5a) return code + 0x20;
    if (code >= 0x61 && code <= 0x7a) return code - 0x20;
    return undefined;
}

/** The code point at `i`, which the caller has bounds-checked. */
function codeAt(text: string, i: number): number {
    const code = text.codePointAt(i);
    if (code === undefined) throw new Error(`no character at ${i} of ${JSON.stringify(text)}`);
    return code;
}

function literal(ch: string, fold: boolean): string {
    const code = codeAt(ch, 0);
    const other = fold ? otherCase(code) : undefined;
    if (code > 0xff) throw new Error(`a WeiDU regexp holds one-byte characters, got ${JSON.stringify(ch)}`);
    return other === undefined ? hex(code) : `[${hex(code)}${hex(other)}]`;
}

/** Parses a `[...]` set at `start` (the `[`); returns the JavaScript class and the index past `]`. */
function charSet(pattern: string, start: number, fold: boolean): [string, number] {
    let i = start + 1;
    const complement = pattern[i] === "^";
    if (complement) i++;
    const codes = new Set<number>();
    let first = true;
    while (i < pattern.length && (first || pattern[i] !== "]")) {
        first = false;
        const from = codeAt(pattern, i);
        if (pattern[i + 1] === "-" && i + 2 < pattern.length && pattern[i + 2] !== "]") {
            const to = codeAt(pattern, i + 2);
            if (to < from)
                throw new Error(`regexp ${JSON.stringify(pattern)}: set range ${pattern.slice(i, i + 3)} is reversed`);
            for (let c = from; c <= to; c++) codes.add(c);
            i += 3;
        } else {
            codes.add(from);
            i++;
        }
    }
    if (i >= pattern.length) throw new Error(`regexp ${JSON.stringify(pattern)}: unterminated [ at ${start}`);
    // Folded into a second set: adding to the set being iterated would visit the additions.
    const folded = new Set(codes);
    if (fold) {
        for (const c of codes) {
            const other = otherCase(c);
            if (other !== undefined) folded.add(other);
        }
    }
    const body = [...folded].map((c) => hex(c)).join("");
    // An empty complemented set matches any character, an empty plain one none: `[^]` and `[]` in JavaScript.
    return [`[${complement ? "^" : ""}${body}]`, i + 1];
}

/** Translates a `Str` pattern to JavaScript source; capturing groups keep their numbers. */
function translate(pattern: string, fold: boolean): string {
    let out = "";
    // Whether the last emitted piece is an atom a postfix operator may follow; `Str` reads one at the start of the
    // pattern or of a group or alternative as a literal.
    let atom = false;
    for (let i = 0; i < pattern.length;) {
        const ch = pattern[i] as string;
        if (ch === "\\") {
            const next = pattern[i + 1];
            if (next === undefined) throw new Error(`regexp ${JSON.stringify(pattern)} ends in a backslash`);
            i += 2;
            if (next === "(") {
                out += "(";
                atom = false;
            } else if (next === ")") {
                out += ")";
                atom = true;
            } else if (next === "|") {
                out += "|";
                atom = false;
            } else if (next === "b") {
                out += "\\b";
                atom = false;
            } else if (SPECIAL.has(next)) {
                out += literal(next, fold);
                atom = true;
            } else {
                throw new Error(`regexp ${JSON.stringify(pattern)}: \\${next} is not supported`);
            }
            continue;
        }
        if ((ch === "*" || ch === "+" || ch === "?") && atom) {
            out += ch;
            atom = false;
            i++;
            continue;
        }
        if (ch === ".") {
            out += "[^\\n]";
            atom = true;
            i++;
        } else if (ch === "^") {
            out += "(?:^|(?<=\\n))";
            atom = false;
            i++;
        } else if (ch === "$") {
            out += "(?=\\n|$)";
            atom = false;
            i++;
        } else if (ch === "[") {
            const [cls, end] = charSet(pattern, i, fold);
            out += cls;
            atom = true;
            i = end;
        } else {
            out += literal(ch, fold);
            atom = true;
            i++;
        }
    }
    return out;
}

/** One `Str` pattern compiled twice: sticky, to match at a position, and global, to search from one. */
export interface StrRegex {
    readonly at: RegExp;
    readonly search: RegExp;
}

const cache = new Map<string, StrRegex>();

/** The `Str` pattern compiled once per (pattern, fold); `fold` is `Str.regexp_case_fold`. */
export function strRegex(pattern: string, fold: boolean): StrRegex {
    const key = `${fold ? "i" : "c"}${pattern}`;
    let re = cache.get(key);
    if (re === undefined) {
        const source = translate(pattern, fold);
        re = { at: new RegExp(source, "y"), search: new RegExp(source, "g") };
        cache.set(key, re);
    }
    return re;
}

/** `Str.string_match`: a match starting at `at`, or null. */
function matchAt(re: StrRegex, text: string, at: number): RegExpExecArray | null {
    re.at.lastIndex = at;
    return re.at.exec(text);
}

/**
 * `Str.search_forward`: the first match starting at or after `from`, or null. Both engines backtrack and take the
 * leftmost match, the first alternative that succeeds and greedy repeats, so the match is the same.
 */
export function searchForward(re: StrRegex, text: string, from: number): RegExpExecArray | null {
    re.search.lastIndex = from;
    return re.search.exec(text);
}

/**
 * WeiDU's `STRING_MATCHES_REGEXP`, case-folded, as a boolean: `Str.string_match` from position 0, with no end
 * anchor, so `ring05` also selects `ring05a`. (WeiDU's own expression yields 0 for a match.)
 */
export function stringMatchesRegexp(text: string, pattern: string): boolean {
    return matchAt(strRegex(pattern, true), text, 0) !== null;
}

/** `Str`'s replacement template: `\0` to `\9` insert a group, `\\` a backslash. */
export function expandTemplate(template: string, m: RegExpExecArray): string {
    let out = "";
    for (let i = 0; i < template.length; i++) {
        const ch = template[i] as string;
        if (ch !== "\\") {
            out += ch;
            continue;
        }
        const next = template[++i];
        if (next === "\\") {
            out += "\\";
        } else if (next !== undefined && next >= "0" && next <= "9") {
            const group = m[Number(next)];
            if (group === undefined)
                throw new Error(`replacement ${JSON.stringify(template)}: group ${next} did not match`);
            out += group;
        } else {
            throw new Error(`replacement ${JSON.stringify(template)}: \\${next ?? ""} is not a Str template escape`);
        }
    }
    return out;
}

/** `Str.global_replace`: every non-overlapping match, left to right, replaced by the expanded template. */
export function globalReplace(text: string, pattern: string, template: string, fold: boolean): string {
    const re = strRegex(pattern, fold);
    let out = "";
    let from = 0;
    for (let at = 0; at <= text.length;) {
        const m = searchForward(re, text, at);
        if (m === null) break;
        out += text.slice(from, m.index) + expandTemplate(template, m);
        const end = m.index + m[0].length;
        from = end;
        // An empty match advances by one character, copying it, as `Str.global_substitute` does.
        if (end === m.index) {
            if (end < text.length) out += text[end];
            from = end + 1;
        }
        at = from;
    }
    return out + text.slice(from);
}

/**
 * WeiDU's `REPLACE_EVALUATE`: from each match onward, the template `replacement(match)` returns (WeiDU's
 * variables already substituted) replaces the first match of the rest of the text, and the search resumes the
 * template's length past where the match started.
 */
export function replaceEvaluate(
    text: string,
    pattern: string,
    fold: boolean,
    replacement: (match: RegExpExecArray) => string,
): { text: string; replaced: number } {
    const re = strRegex(pattern, fold);
    let work = text;
    let replaced = 0;
    for (let i = 0; i <= work.length;) {
        const m = searchForward(re, work, i);
        if (m === null) break;
        const template = replacement(m);
        const after = work.slice(m.index);
        // `Str.replace_first` over the rest: its own first match, which the anchors may place differently since
        // the rest starts a line for `^`.
        const first = searchForward(re, after, 0);
        if (first === null) throw new Error(`REPLACE_EVALUATE: ${JSON.stringify(pattern)} matched once and not again`);
        work =
            work.slice(0, m.index) +
            after.slice(0, first.index) +
            expandTemplate(template, first) +
            after.slice(first.index + first[0].length);
        replaced++;
        i = m.index + template.length;
    }
    return { text: work, replaced };
}
