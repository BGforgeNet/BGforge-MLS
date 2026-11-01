// Hand-written from IESDP file_formats/ie_formats/are_v1.htm "V1.0 Containers". 0xc0 bytes. The first-item index
// and item count name a range of the area's item table; item removal maintains them.

import { i32, u16, u32, u8 } from "typed-binary";
import { arraySpec, charsSpec, type FieldSpec, type SpecData } from "../../spec/types";

export const areContainerSpec = {
    name: charsSpec(32),
    x: { codec: u16 },
    y: { codec: u16 },
    containerType: { codec: u16 },
    lockDifficulty: { codec: u16 },
    flags: { codec: u32 },
    trapDetectionDifficulty: { codec: u16 },
    trapRemovalDifficulty: { codec: u16 },
    isTrapped: { codec: u16 },
    trapDetected: { codec: u16 },
    trapLaunchX: { codec: u16 },
    trapLaunchY: { codec: u16 },
    boundingBox: arraySpec({ element: { codec: u16 }, count: 4 }),
    firstItemIndex: { codec: u32, role: "reserved" },
    itemCount: { codec: u32, role: "reserved" },
    trapScript: { ...charsSpec(8), ref: { kind: "resource", type: "BCS" } },
    firstVertexIndex: { codec: u32 },
    vertexCount: { codec: u16 },
    triggerRange: { codec: u16 },
    owner: charsSpec(32),
    keyItem: { ...charsSpec(8), ref: { kind: "resource", type: "ITM" } },
    breakDifficulty: { codec: u32 },
    lockpickString: { codec: i32, ref: { kind: "strref" } },
    unused: arraySpec({ element: { codec: u8 }, count: 56 }),
} satisfies Record<string, FieldSpec>;

export type AreContainerData = SpecData<typeof areContainerSpec>;
