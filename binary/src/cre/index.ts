/** The CRE parser API is a display projection of the Rust core. */
import type { BinaryParser } from "../types";
import { creBytes, creDocument, parseCre } from "./core";
export { creBytes, creDocument } from "./core";
export { creTree } from "./tree";

export const creParser = {
    id: "cre",
    name: "Infinity Engine CRE v1",
    extensions: ["cre"],
    family: "infinity-engine",
    parse: parseCre,
    serialize: (result) => creBytes(creDocument(result)),
} satisfies BinaryParser;
