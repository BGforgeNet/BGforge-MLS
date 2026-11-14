/** Conversion outcomes consumed by the notes renderer. */
import type { LossReport } from "../../image/index.ts";

export type ConversionPlan =
    | { outcome: "lossless"; report: LossReport }
    | { outcome: "lossy"; report: LossReport }
    | { outcome: "refused"; reason: string };
