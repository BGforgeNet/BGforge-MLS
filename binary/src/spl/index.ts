/**
 * Infinity Engine SPL v1 entry. The Rust core locates records and writes bytes; the shared spec walk
 * supplies the display tree and snapshot data. The synchronous parser API needs no host initialization.
 */

import type { BinaryParser } from "../types";
import { parseSpl, splBytes, splDocument } from "./core";
export { splBytes, splDocument, splFromDocument } from "./core";
export { splTree } from "./tree";

export const splParser: BinaryParser = {
    id: "spl",
    name: "Infinity Engine SPL v1",
    extensions: ["spl"],
    family: "infinity-engine",
    parse: parseSpl,
    serialize: (result) => splBytes(splDocument(result)),
};
