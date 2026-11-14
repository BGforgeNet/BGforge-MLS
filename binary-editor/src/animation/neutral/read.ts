/**
 * Read one animation set into the neutral model.
 *
 * This is the only place that turns an install's bytes into the model, and it deliberately does the least
 * it can: it resolves WHICH files the set draws (the scheme layer already answers that), parses each one
 * once, and records the interpretation that says which stored cycle is which facing. The parsed animations
 * are kept exactly as the codec produced them - see `model.ts` for why that is the whole point.
 */
import { type AnimationSet } from "../animation-index";
import { readNeutralSetCore } from "../core-set";
import { type StanceIo } from "../set-stances";
import { type NeutralSet } from "./model";

export interface NeutralReadOptions {
    /** The flavour the set was read from, recorded on the identity - "tob", "bgee", ... */
    flavour: string;
}

export function readNeutralSet(set: AnimationSet, io: StanceIo, options: NeutralReadOptions): NeutralSet {
    return readNeutralSetCore(set, io, options).set;
}
