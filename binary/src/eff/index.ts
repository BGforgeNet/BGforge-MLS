/** The EFF parser API is a display projection of the Rust core. */
import type { BinaryParser } from "../types";
import { effBytes, effDocument, parseEff } from "./core";
export { effBytes, effDocument } from "./core";
export { effTree } from "./tree";

export const effParser = {
    id: "eff",
    name: "Infinity Engine EFF v2",
    extensions: ["eff"],
    family: "infinity-engine",
    parse: parseEff,
    serialize: (result) => effBytes(effDocument(result), result.opaqueRanges),
} satisfies BinaryParser;
