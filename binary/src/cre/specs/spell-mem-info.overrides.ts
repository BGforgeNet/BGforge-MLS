import type { FieldSpec } from "../../spec/types";
import { CreSpellType } from "../types";
import { creSpellMemInfoSpec } from "./spell-mem-info";

export const creSpellMemInfoSpecAnnotated = {
    ...creSpellMemInfoSpec,
    spellType: { ...creSpellMemInfoSpec.spellType, enum: CreSpellType },
    // The core maintains this level's range in the flat memorized-spells table on every structure operation.
    // Physical range order need not match level order. Reserved fields expose their values without allowing
    // edits that would detach a spell from its owner; the core also supports a validated count clamp.
    firstMemorizedSpellIndex: { ...creSpellMemInfoSpec.firstMemorizedSpellIndex, role: "reserved" as const },
    memorizedSpellCount: { ...creSpellMemInfoSpec.memorizedSpellCount, role: "reserved" as const },
} satisfies Record<string, FieldSpec>;
