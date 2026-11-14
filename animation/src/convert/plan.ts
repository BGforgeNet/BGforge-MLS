/** Conversion outcomes consumed by the notes renderer. */
import type { LossReport } from "@bgforge/image";

export type ConversionPlan =
    | { outcome: "lossless"; report: LossReport }
    | { outcome: "lossy"; report: LossReport }
    | { outcome: "refused"; reason: string };
