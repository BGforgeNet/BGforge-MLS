// Hand-written from IESDP file_formats/ie_formats/are_v1.htm "V1.0 File header" (BG1 / BG2 / BGEE shape; PST
// moves the automap fields). IESDP keeps no data file for ARE, so the generator cannot produce it. The section
// offsets and counts are structure an area edit maintains.

import { arraySpec, charsSpec, type FieldSpec, type SpecData } from "../../spec/types";
import { u16, u32, u8 } from "typed-binary";

const offset = { codec: u32, role: "derivedOffset" } as const;
const count32 = { codec: u32, role: "derivedCount" } as const;
const count16 = { codec: u16, role: "derivedCount" } as const;

export const areHeaderSpec = {
    signature: charsSpec(4),
    version: charsSpec(4),
    wed: { ...charsSpec(8), ref: { kind: "resource", type: "WED" } },
    lastSaved: { codec: u32 },
    areaFlags: { codec: u32 },
    northArea: { ...charsSpec(8), ref: { kind: "resource", type: "ARE" } },
    northFlags: { codec: u32 },
    eastArea: { ...charsSpec(8), ref: { kind: "resource", type: "ARE" } },
    eastFlags: { codec: u32 },
    southArea: { ...charsSpec(8), ref: { kind: "resource", type: "ARE" } },
    southFlags: { codec: u32 },
    westArea: { ...charsSpec(8), ref: { kind: "resource", type: "ARE" } },
    westFlags: { codec: u32 },
    areaTypeFlags: { codec: u16 },
    rainProbability: { codec: u16 },
    snowProbability: { codec: u16 },
    fogProbability: { codec: u16 },
    lightningProbability: { codec: u16 },
    windSpeed: { codec: u16 },
    actorsOffset: offset,
    actorsCount: count16,
    regionsCount: count16,
    regionsOffset: offset,
    spawnPointsOffset: offset,
    spawnPointsCount: count32,
    entrancesOffset: offset,
    entrancesCount: count32,
    containersOffset: offset,
    containersCount: count16,
    itemsCount: count16,
    itemsOffset: offset,
    verticesOffset: offset,
    verticesCount: count16,
    ambientsCount: count16,
    ambientsOffset: offset,
    variablesOffset: offset,
    variablesCount: count32,
    // IESDP types these two as words; no install's area uses them and WeiDU's item removal does not move them.
    tiledObjectFlagsOffset: { codec: u16 },
    tiledObjectFlagsCount: { codec: u16 },
    script: { ...charsSpec(8), ref: { kind: "resource", type: "BCS" } },
    exploredBitmaskSize: count32,
    exploredBitmaskOffset: offset,
    doorsCount: count32,
    doorsOffset: offset,
    animationsCount: count32,
    animationsOffset: offset,
    tiledObjectsCount: count32,
    tiledObjectsOffset: offset,
    songEntriesOffset: offset,
    restInterruptionsOffset: offset,
    automapNotesOffset: offset,
    automapNotesCount: count32,
    projectileTrapsOffset: offset,
    projectileTrapsCount: count32,
    restMovieDay: charsSpec(8),
    restMovieNight: charsSpec(8),
    unused: arraySpec({ element: { codec: u8 }, count: 56 }),
} satisfies Record<string, FieldSpec>;

export type AreHeaderData = SpecData<typeof areHeaderSpec>;
