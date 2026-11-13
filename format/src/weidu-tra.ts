/** Whole-file TRA formatting through source-copy plans. */
import { formatTraText } from "@bgforge/binary/core";
import type { FormatOutput } from "./format-utils";

export function formatTra(text: string): FormatOutput {
    return formatTraText(text);
}
