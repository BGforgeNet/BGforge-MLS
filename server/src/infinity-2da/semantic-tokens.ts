/** The core scans the whole document; this adapter maps column numbers to LSP token types. */
import { defaultCore } from "@bgforge/binary/core";
import { type SemanticTokenSpan, CELL_2DA_COL_TYPES } from "../shared/semantic-tokens";

export function getSemanticTokenSpans(text: string): SemanticTokenSpan[] {
    const result = defaultCore().textRead(text, { format: "2da", profile: "editor" });
    const spans: SemanticTokenSpan[] = [];
    for (const row of result.tokens) {
        // The boundary guarantees two header values followed by complete start/length pairs.
        const line = row[0]!;
        let column = row[1]!;
        for (let i = 2; i < row.length; i += 2) {
            spans.push({
                line,
                startChar: row[i]!,
                length: row[i + 1]!,
                tokenType: CELL_2DA_COL_TYPES[column]!,
                tokenModifiers: 0,
            });
            column = (column + 1) % CELL_2DA_COL_TYPES.length;
        }
    }
    return spans;
}
