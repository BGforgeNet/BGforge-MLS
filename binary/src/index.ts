// Public API surface of @bgforge/binary.
// Pinned by binary/test/public-api.test.ts.

// Core registry and types
export { parserRegistry } from "./registry";
export type {
    BinaryParser,
    ParseOptions,
    ParseResult,
    ParsedField,
    ParsedFieldType,
    ParsedGroup,
    ParseOpaqueRange,
} from "./types";
export type { ExternalRef, FlagsRef } from "./spec/external-ref";

// JSON snapshot helpers
export { createBinaryJsonSnapshot, parseBinaryJsonSnapshot, loadBinaryJsonSnapshot } from "./json-snapshot";
export { getSnapshotPath, getOutputPathForJsonSnapshot } from "./json-snapshot-path";

// Format adapters
export { formatAdapterRegistry } from "./format-adapter";
export type { BinaryFormatAdapter, ProjectedEntry } from "./format-adapter";
export type { CrossRefRelationship, IndexRefRelationship, SliceRefRelationship } from "./cross-ref-relationship";

// Declarative layout schema (per-format editor UI as data)
export { formatLayoutSchema, variantRows } from "./layout-schema-types";
// Shared layout fragment: the EFF v2 body, reused by standalone `.eff` and CRE-embedded v2 effects.
export { effV2BodyLabels, effV2BodyRows } from "./eff/effect-body-layout";
// Shared layout fragment: the ITM/SPL feature block (48-byte effect), also the CRE effStructureVersion-0 effect
// (byte-identical record - IESDP documents them as one structure).
export { featureBlockBodyLabels, featureBlockBodyRows } from "./ie-common/feature-block-layout";
// Shared layout fragments: the ITM/SPL ability headers (parallel records, curated panels per format).
export { itmAbilityBodyLabels, itmAbilityBodyRows } from "./itm/ability-layout";
export { splAbilityBodyLabels, splAbilityBodyRows } from "./spl/ability-layout";
// Spellbook editor structural builders: memorize (append to a memorization range) and remove-orphan
// (drop a memorized spell covered by no range).
export { buildCreMemorizeBytes, buildCreRemoveOrphanMemorizedBytes } from "./cre/entity-ops";
export type {
    DetailBlock,
    DetailPanel,
    DetailRow,
    FieldRef,
    FormatLayout,
    LayoutBlock,
    LayoutChildList,
    LayoutPanel,
    LayoutRow,
    LayoutSubTab,
    LayoutTab,
    LayoutVariant,
} from "./layout-schema-types";

// Presentation schema
export { createFieldKey, toSemanticFieldKey, resolveFieldPresentation } from "./presentation-schema";

// Display lookups
export { resolveStringCharset } from "./display-lookups";

// Numeric contracts
export { getNumericTypeRange, getDomainRange } from "./binary-format-contract";
export type { NumericRange } from "./binary-format-contract";

// String field charsets - single source of truth for "what does ascii-printable mean".
export type { StringCharset } from "./string-charset";
export { isStringAllowedInCharset } from "./string-charset";

// Concrete parser implementations
export { proParser } from "./pro";
export { mapParser } from "./map";
export { itmParser, itmTree } from "./itm";
export type { IeAbilityEffectsSection, IeAbilityEffectsTree, IeRecordRun } from "./ie-common/ability-effects-parser";
export { splParser, splTree } from "./spl";
export { effTree } from "./eff/tree";
export { creTree } from "./cre/tree";
export { projectCoreTree, type IeCoreTree } from "./ie-common/core-tree";
export { effParser } from "./eff";
export { buildDlg, dlgParser, readDlg, serializeDlg, toDlgBuildInput, DlgTransitionFlag } from "./dlg";
export type { Dlg, DlgBuildInput, DlgState, DlgTransition } from "./dlg";
export { creParser } from "./cre";

// Pid -> subType resolution for MAP item / scenery decode. The default
// resolver is backed by a bundled vanilla Fallout 2 lookup table; consumers
// extend coverage by composing custom resolvers - typically a filesystem
// loader pointed at a mod's own `proto/` tree - on top of the default.
export { resolvePidSubType, type PidResolver } from "./pid-resolver";
export {
    loadProDirResolver,
    composePidResolvers,
    type ProResolverResult,
    type ProResolverStats,
} from "./pro-resolver-loader";
export {
    buildFileDerivedParseOptions,
    type FileDerivedParseOptions,
    type FileDerivedDiagnostics,
} from "./parse-options";

// IE opcode relationship data (param labels, enum tables, engine availability), one entry per engine reading
// of each number. Reach for `opcodeReading` rather than indexing `OpcodeReadings` directly - it owns the
// engine match and the fallback, so a consumer cannot pick a different reading than the rest of the editor.
export { OpcodeReadings } from "./ie-common/opcode-relationships";
export type { OpcodeRelationship } from "./ie-common/opcode-relationships";
export { opcodeReading, opcodeNames, opcodeNameDiffers, engineForFlavour } from "./ie-common/opcode-reading";

// Infinity Engine KEY/BIF archives: read an installed game's resource namespace (chitin.key + its BIFs).
// Read-only and streamed - a large BIF is never bulk-loaded. Entry point: openGame(dir).
export {
    parseKey,
    openBif,
    openTlk,
    parseIds,
    parse2daRowNames,
    parse2daTable,
    openGame,
    detectGameIdentity,
    bufferSource,
    fileSource,
    resourceTypeExt,
    resourceTypeCode,
} from "./archive";
export type {
    KeyIndex,
    KeyBifEntry,
    KeyResource,
    BifArchive,
    BifFileEntry,
    BifTilesetEntry,
    Tlk,
    TlkOptions,
    TwoDaRow,
    TwoDaTable,
    ByteSource,
    Game,
    GameResourceRef,
    ResourceLocation,
    OpenGameOptions,
    GameIdentity,
    IeVariant,
    IeScriptStyle,
    IeFlavour,
} from "./archive";

// Side-effect: populate the parser and format-adapter registries.
import "./register-formats";
