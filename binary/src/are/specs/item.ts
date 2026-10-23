// Hand-written from IESDP file_formats/ie_formats/are_v1.htm "V1.0 Items". 0x14 bytes.

import { u16, u32 } from "typed-binary";
import { charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const areItemSpec = {
    item: { ...charsSpec(8), ref: { kind: "resource", type: "ITM" } },
    expirationTime: { codec: u16 },
    quantity1: { codec: u16 },
    quantity2: { codec: u16 },
    quantity3: { codec: u16 },
    flags: { codec: u32 },
} satisfies Record<string, FieldSpec>;

export type AreItemData = SpecData<typeof areItemSpec>;
