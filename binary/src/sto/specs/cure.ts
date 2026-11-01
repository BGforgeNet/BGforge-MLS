// Auto-generated from IESDP _data/file_formats/sto_v1/cure.yml. Do not hand-edit.

import { u32 } from "typed-binary";
import { charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const stoCureSpec = {
    spellname: charsSpec(8),
    price: { codec: u32, description: "Spell price" },
} satisfies Record<string, FieldSpec>;

export type StoCureData = SpecData<typeof stoCureSpec>;
