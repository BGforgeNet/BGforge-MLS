/**
 * The Rust core as a host reaches it: the boundary's types and the shim that drives the built module
 * (`binary/wasm/formats-ie.wasm`, from `pnpm core:build`).
 */

export { Status } from "./boundary";
export type {
    CoreExports,
    CoreInfo,
    Diagnostic,
    DiagnosticPath,
    DocState,
    EffectRange,
    FormatInfo,
    Journal,
    Layout,
    Op,
    OpResult,
    Opened,
    Records,
    Section,
    SectionInfo,
    Severity,
    TextReadOptions,
    TextReadResult,
    TextFormatResult,
    IdsReadResult,
    TwoDaReadResult,
    TextSpan,
    TraReadResult,
    TraWritePlan,
    TlkRead,
    TlkRangeRead,
    TlkRow,
    TlkEntry,
    Value,
} from "./boundary";
export { CoreError, createCore, instantiateCore } from "./wasm";
export type { Core, CoreDoc, CoreTlk, CoreSource, CoreLease, Outcome } from "./wasm";
export { defaultCore } from "./runtime";
export type { ImageMetadata, ImageEncode, ImageOperation } from "./image";
export type { AnimationOperation, AnimationResourceSpan, AnimationTableRow } from "./animation";
export {
    readTraFile,
    readTraEntries,
    rewriteTraEntries,
    appendTraEntries,
    updateTraEntries,
    updateTraFile,
    formatTraText,
    readInstallerTra,
    traEntries,
} from "./tra";
export type { TraEntry, TraEntryBatch } from "./tra";
