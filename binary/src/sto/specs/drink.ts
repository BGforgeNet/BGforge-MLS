// Auto-generated from IESDP _data/file_formats/sto_v1/drink.yml. Do not hand-edit.

import { i32, u32 } from "typed-binary";
import { charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const stoDrinkSpec = {
    rumor: charsSpec(8),
    name: { codec: i32, ref: { kind: "strref" }, description: "Drink name strref" },
    price: { codec: u32, description: "Drink price" },
    strength: { codec: u32, description: "Alcoholic strength" },
} satisfies Record<string, FieldSpec>;

export type StoDrinkData = SpecData<typeof stoDrinkSpec>;
