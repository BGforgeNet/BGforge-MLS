// Auto-generated from IESDP _data/file_formats/sto_v1/item.yml. Do not hand-edit.

import { u16, u32 } from "typed-binary";
import { charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const stoItemSpec = {
    name: charsSpec(8),
    expirationTime: { codec: u16, description: "Item expiration time (replace with drained item)" },
    charges1: { codec: u16, description: "Quantity/Charges 1" },
    charges2: { codec: u16, description: "Quantity/Charges 2" },
    charges3: { codec: u16, description: "Quantity/Charges 3" },
    flags: { codec: u32, description: "Flags - bit 0: Identified - bit 1: Unstealable - bit 2: Stolen - bit 3: **Undroppable**" },
    amount: { codec: u32, description: "Amount of this item in stock" },
    infinite: { codec: u32, description: "Infinite supply flag (0=limited stock, 1=infinite stock) Items with this flag set are automatically shown as identified" },
} satisfies Record<string, FieldSpec>;

export type StoItemData = SpecData<typeof stoItemSpec>;
