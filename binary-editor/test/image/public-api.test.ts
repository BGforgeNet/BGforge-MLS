/**
 * Pins the public surface of @bgforge/binary-editor/image against the symbols its actual consumers import: the VS Code
 * image editor and its webview (`client/src/image-editor`), the IE resource viewer's thumbnails and creature
 * index (`client/src/ie-resources`), the gallery worker (`client/src/gallery/worker-core.ts`), the animation
 * library (`binary-editor/src/animation`), and `scripts/bench-images.mts`. The three Buffer-free subpaths
 * (`./frame-anchor`, `./ie-direction`, `./compose-parts`) are a separate surface and are not pinned here.
 * Adding a new public symbol requires extending this list; removing one fails this test before downstream
 * callers see the break.
 */

import { describe, it, expect } from "vitest";
import * as image from "@bgforge/binary-editor/image";
import type {
    Animation,
    AnimationMeta,
    BamV2PageWrite,
    CreatureColors,
    DirectionLayout,
    Facing,
    Frame,
    FrmConvertOpts,
    IndexedAnimation,
    IndexedSourceFormat,
    LossKind,
    PvrzPageCache,
    PvrzResolver,
    Rgba,
    RgbaAnimation,
    Sequence,
    SourceFormat,
} from "@bgforge/binary-editor/image";

const REQUIRED_VALUE_EXPORTS = [
    // Shared model
    "FRM_FACINGS",
    "emptyPalette",
    "cloneImageAnimation",
    "isRgbaAnimation",
    "mirrorFacing",
    "mirrorFrame",
    "transparentIndexOf",
    "ieFacingsForStride",
    "interpretIeDirections",
    "composeParts",
    "cycleDrawsArt",
    "drawsCycle",
    // Format codecs
    "readBmpPalette",
    "readBmpRgba",
    "retainBamV2Frames",
    "parseFrm",
    "openFrmLazy",
    "prepareFrmPixels",
    "freeFrmPixels",
    "frmPacketView",
    "firstFrmFrame",
    "withFirstImageFrame",
    "indexedPngCore",
    "warmImageCore",
    "readBamCore",
    "parseBamCore",
    "serializeBamCore",
    "readBmpCore",
    "readBmpPaletteCore",
    "parseGradientCore",
    "applyCreatureCore",
    "openBamLazy",
    "openBamV2Lazy",
    "prepareBamPixels",
    "freeBamPixels",
    "cloneBamAnimation",
    "bamPacketView",
    "writeBamLazy",
    "combineBamSourcesCore",
    "splitBamPairCore",
    "splitBamBlocksCore",
    "serializeFrm",
    "combineFrmDirections",
    "splitFrmDirections",
    "parseBamV1",
    "decodeBamV1Frames",
    "readBamV1",
    "readBamV1Tables",
    "isBamV2",
    "readBamV2Structure",
    "decodeBamV2",
    "createPvrzPageCache",
    "pvrzResourceName",
    "serializeBamV2",
    "serializeBamV1",
    "decodeBamV2Core",
    "decodeBamV2FramesCore",
    "readBamV2StructureCore",
    "serializeBamV2Core",
    "createPvrzCoreCache",
    "combineIeBamPair",
    "splitIeBamBlocks",
    "splitIeBamPair",
    "isBamc",
    "decodeBamc",
    "encodeBamc",
    "encodeIndexedPng",
    "encodeTruecolourPng",
    "decodeIndexedPng",
    "decodeTruecolourPng",
    // Palettes
    "parsePal",
    "serializePal",
    "CREATURE_RANGES",
    "applyCreatureColors",
    "creatureColorsAt",
    "parseGradientTable",
    "DEFAULT_FALLOUT_PALETTE",
    "combineFrmLazy",
    "loadImage",
    // Conversion
    "LossReport",
    "convertToBam",
    "convertToBamV2",
    "convertToFrm",
    "convertToIndexed",
    "convertToRgba",
    "frmDirectionMode",
    "needsFreshPages",
    // Import/export codecs
    "exportPngDirectory",
    "importPngDirectory",
    "exportApngPerDirection",
] as const;

/**
 * The public TYPE surface, pinned by naming each type in a signature.
 *
 * Enforced by `tsc --noEmit` (the typecheck gate), not by the assertion below: vitest strips types, so a type
 * dropped from the barrel fails this file's COMPILE, never its run.
 *
 * Never called; the arity assertion keeps the count honest so a name cannot be quietly dropped along with its
 * parameter. Extend it alongside REQUIRED_VALUE_EXPORTS when a public type is added.
 */
function pinPublicTypes(
    animation: Animation,
    meta: AnimationMeta,
    indexed: IndexedAnimation,
    rgba: RgbaAnimation,
    sequence: Sequence,
    frame: Frame,
    pixel: Rgba,
    facing: Facing,
    layout: DirectionLayout,
    source: SourceFormat,
    indexedSource: IndexedSourceFormat,
    resolver: PvrzResolver,
    pageWrite: BamV2PageWrite,
    colors: CreatureColors,
    loss: LossKind,
    frmOpts: FrmConvertOpts,
    pageCache: PvrzPageCache,
): number {
    return [
        animation,
        meta,
        indexed,
        rgba,
        sequence,
        frame,
        pixel,
        facing,
        layout,
        source,
        indexedSource,
        resolver,
        pageWrite,
        colors,
        loss,
        frmOpts,
        pageCache,
    ].length;
}

describe("@bgforge/binary-editor/image public API", () => {
    it("exports every public type by name", () => {
        expect(pinPublicTypes).toHaveLength(17);
    });

    for (const name of REQUIRED_VALUE_EXPORTS) {
        it(`exports ${name}`, () => {
            expect((image as Record<string, unknown>)[name]).toBeDefined();
        });
    }

    it("exports nothing beyond the pinned surface", () => {
        expect(Object.keys(image).sort()).toEqual([...REQUIRED_VALUE_EXPORTS].sort());
    });
});
