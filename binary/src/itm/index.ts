/**
 * Infinity Engine ITM v1 entry. The Rust core locates records and writes bytes; the shared spec walk
 * supplies the display tree and snapshot data. The synchronous parser API needs no host initialization.
 */

import type { BinaryParser } from "../types";
import { parseItm, itmBytes, itmDocument } from "./core";
export { itmBytes, itmDocument, itmFromDocument } from "./core";
export { itmTree } from "./tree";

export const itmParser: BinaryParser = {
    id: "itm",
    name: "Infinity Engine ITM v1",
    extensions: ["itm"],
    family: "infinity-engine",
    parse: parseItm,
    serialize: (result) => itmBytes(itmDocument(result)),
};
