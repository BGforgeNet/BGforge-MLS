/** Column alignment and content-safety checks are owned by the shared text core. */
import { defaultCore } from "@bgforge/binary/core";
import type { FormatOutput } from "./format-utils";

export function format2da(text: string): FormatOutput {
    const result = defaultCore().textFormat(text, { format: "2da", profile: "editor" });
    return result.warning ? { text: result.text, warning: result.warning } : { text: result.text };
}
