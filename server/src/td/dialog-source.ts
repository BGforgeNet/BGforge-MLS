/** Parses authored TD through the portable core while retaining source edit ranges. */
import { createTDSourceParser, defaultTransformCore } from "@bgforge/transform-core";

export const parseTDSource = createTDSourceParser(defaultTransformCore());
