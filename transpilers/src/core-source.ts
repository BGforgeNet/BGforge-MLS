import { createTDSourceParser } from "../../crates/transform-core/td-source";
import { defaultTransformCore } from "../../crates/transform-core/runtime";

/** Parses the original unsaved source, retaining the editor's UTF-16 edit anchors. */
export function parseTDSourceCore(text: string) {
    return createTDSourceParser(defaultTransformCore())(text);
}
