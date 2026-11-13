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
    TlkRead,
    TlkRangeRead,
    TlkRow,
    TlkEntry,
    Value,
} from "./boundary";
export { CoreError, createCore, instantiateCore } from "./wasm";
export type { Core, CoreDoc, CoreTlk, Outcome } from "./wasm";
export { defaultCore } from "./runtime";
