// Auto-generated from IESDP _data/file_formats/sto_v1/header.yml. Do not hand-edit.

import { i32, u16, u32, u8 } from "typed-binary";
import { arraySpec, charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const stoHeaderSpec = {
    signature: charsSpec(4),
    version: charsSpec(4),
    type: { codec: u32, description: "Type (0=Store, 1=Tavern, 2=Inn, 3=Temple, 5=Container)" },
    name: { codec: i32, ref: { kind: "strref" }, description: "name" },
    flags: { codec: u32, description: "Flags - bit 0: User allowed to buy - bit 1: User allowed to sell - bit 2: User allowed to identify items - bit 3: User allowed to steal - bit 4: User allowed to donate money - bit 5: User allowed to ...", docUrl: "https://gibberlings3.github.io/iesdp/file_formats/ie_formats/sto_v1.htm" },
    sellMarkup: { codec: u32, description: "Store \"sell price markup\" (percentage of base price store charges for items)" },
    buyMarkup: { codec: u32, description: "Store \"buy price markup\" (percentage of base price store is willing to pay)" },
    depreciation: { codec: u32, description: "Depreciation rate" },
    chanceOfStealFailure: { codec: u16, description: "% chance of steal failure" },
    capacity: { codec: u16, description: "Capacity (0=unlimited)" },
    unused1: arraySpec({ element: { codec: u8 }, count: 8 }),
    buyOffset: { codec: u32, description: "Offset to items purchased section" },
    buyCount: { codec: u32, description: "Count of items in items purchased section" },
    itemsOffset: { codec: u32, description: "Offset to items for sale section" },
    itemsCount: { codec: u32, description: "Count of items for sale" },
    lore: { codec: u32, description: "Lore" },
    identificationPrice: { codec: u32, description: "ID Price" },
    rumorsTavern: charsSpec(8),
    drinksOffset: { codec: u32, description: "Offset to drinks section" },
    drinksCounts: { codec: u32, description: "Count of drinks" },
    rumorsTemple: charsSpec(8),
    roomFlags: { codec: u32, description: "Room flags - bit 0: Peasant - bit 1: Merchant - bit 2: Noble - bit 3: Royal" },
    roomPricePeasant: { codec: u32, description: "Price of a peasant room" },
    roomPriceMerchant: { codec: u32, description: "Price of a merchant room" },
    roomPriceNoble: { codec: u32, description: "Price of a noble room" },
    roomPriceRoyal: { codec: u32, description: "Price of a royal room" },
    curesOffset: { codec: u32, description: "Offset to cures section" },
    curesCount: { codec: u32, description: "Count of cures" },
    unused2: arraySpec({ element: { codec: u8 }, count: 36 }),
} satisfies Record<string, FieldSpec>;

export type StoHeaderData = SpecData<typeof stoHeaderSpec>;
