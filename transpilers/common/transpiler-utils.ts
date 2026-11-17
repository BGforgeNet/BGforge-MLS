/**
 * Extract `@tra filename.ext` from source text.
 *
 * The @tra tag tells the Translation service which .tra/.msg file provides
 * translation strings for inlay hints, hover, and go-to-definition.
 * It can appear as a one-line JSDoc comment holding `@tra file.tra`, or inside
 * a multi-line JSDoc block. We extract it from the authored source
 * and re-emit it in the transpiled output so the
 * Translation service works on both source and output files.
 *
 * @returns The filename (e.g. "smarter_familiars.tra"), or undefined if absent
 */
export function extractTraTag(text: string): string | undefined {
    const match = text.match(/@tra\s+([\w-]+\.(?:tra|msg))/);
    return match?.[1];
}

/**
 * Build the standard generated-file header shared by all transpilers: an
 * optional `@tra <tag>` doc-comment line followed by a "do not edit" block
 * and a trailing blank line.
 *
 * @param sourceName Source file name referenced in the comment.
 * @param traTag Optional `@tra` filename to preserve in the output header.
 * @param terse TD uses a terser one-line wording; TSSL/TBAF use the verbose form.
 */
export function makeGeneratedHeader(sourceName: string, traTag: string | undefined, terse = false): string {
    const traLine = traTag ? `/** @tra ${traTag} */\n` : "";
    const message = terse
        ? `Generated from ${sourceName} - do not edit`
        : `Do not edit. This file is generated from ${sourceName}. Make your changes there and regenerate this file.`;
    return `${traLine}/* ${message} */\n\n`;
}
