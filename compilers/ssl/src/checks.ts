/**
 * The compiler's named checks: warnings a script can silence one at a time with a `bgforge-ignore` comment
 * (`ignore-directives.ts`). The name is the check's whole identity - it is what the author writes in the
 * comment and what the warning shows in brackets so they can.
 */

/** What starts a comment that silences a check. */
export const IGNORE_PREFIX = "bgforge-ignore";

export const CHECKS = {
    "no-reply":
        "dialog option on a path that sets no reply: the engine keeps the previous reply and runs the choice in that reply's script",
    "lost-option": "dialog option added before a reply on the same path: setting the reply clears it",
} as const;

export type CheckId = keyof typeof CHECKS;

export function isCheckId(id: string): id is CheckId {
    return Object.hasOwn(CHECKS, id);
}

/** The warning text for a finding of `check`, ending in the name a directive uses. */
export function checkMessage(check: CheckId): string {
    return `${CHECKS[check]} [${check}]`;
}
