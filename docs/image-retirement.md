# Image and animation retirement inventory

The image and animation codecs and set resolution run in the Rust core.
The remaining host surface supplies transport, editor state and browser geometry.

## Remaining modules

| Module | Current responsibility |
|---|---|
| `animation/src/animation-facets.ts` | Host contract, routing, diagnostics or public exports |
| `animation/src/animation-index.ts` | Native index projection, install I/O and cache lifetime |
| `animation/src/animation-ini-write.ts` | Native declaration and table adapters |
| `animation/src/animation-ini.ts` | Native declaration and table adapters |
| `animation/src/animation-schemes/actions.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/bands.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/character.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/layers.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/layout.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/members.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-schemes/part-tables.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/animation-tables/bg2.ts` | Table regeneration inputs and types |
| `animation/src/animation-tables/effects.ts` | Table regeneration inputs and types |
| `animation/src/animation-tables/index.ts` | Native declaration and table adapters |
| `animation/src/animation-tables/table.ts` | Table regeneration inputs and types |
| `animation/src/convert/allocate.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/convert/convert.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/convert/declaration-files.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/convert/notes.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/convert/plan.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/convert/target.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `animation/src/core-members.ts` | Core handle, byte transport and typed projection adapter |
| `animation/src/core-set.ts` | Core handle, byte transport and typed projection adapter |
| `animation/src/facet-labels.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/game-handle.ts` | Host contract, routing, diagnostics or public exports |
| `animation/src/group-labels.ts` | Editor vocabulary, browser labels, geometry and native projection types |
| `animation/src/ids-tables.ts` | Host contract, routing, diagnostics or public exports |
| `animation/src/index.ts` | Host contract, routing, diagnostics or public exports |
| `animation/src/io/set-manifest.ts` | Core set facade, artifact transport or export manifest |
| `animation/src/neutral/model.ts` | Core set facade, artifact transport or export manifest |
| `animation/src/neutral/read.ts` | Core set facade, artifact transport or export manifest |
| `animation/src/neutral/write.ts` | Core set facade, artifact transport or export manifest |
| `animation/src/set-palette.ts` | Resource I/O, native set projection and editor overlays |
| `animation/src/set-stances.ts` | Resource I/O, native set projection and editor overlays |
| `animation/src/set-tiles.ts` | Resource I/O, native set projection and editor overlays |
| `animation/src/skipped.ts` | Host contract, routing, diagnostics or public exports |
| `image/src/bam/bamc.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/pair.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/parse.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/selective.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/serialize.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/v2-parse.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/v2-serialize.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bam/v2-structure.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/bmp/parse.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/convert/directions.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/index.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/loss-report.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/palette-remap.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/to-bam.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/to-bamv2.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/to-frm.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/to-indexed.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/convert/to-rgba.ts` | Editor conversion policy, target choices, diagnostics and core adapters |
| `image/src/core-artifacts.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/core.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/frm/combine.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/frm/parse.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/frm/serialize.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/frm/split.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/ie-core.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/ie-lazy.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/ie-pair.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/ie-v2-core.ts` | Core handle, byte transport and typed projection adapter |
| `image/src/index.ts` | Host contract, routing, diagnostics or public exports |
| `image/src/internal.ts` | Host contract, routing, diagnostics or public exports |
| `image/src/io/apng-io.ts` | Core set facade, artifact transport or export manifest |
| `image/src/io/manifest.ts` | Core set facade, artifact transport or export manifest |
| `image/src/io/png-directory.ts` | Core set facade, artifact transport or export manifest |
| `image/src/limits.ts` | Host contract, routing, diagnostics or public exports |
| `image/src/load.ts` | Host contract, routing, diagnostics or public exports |
| `image/src/model/anchor-align.ts` | Editable model, browser geometry and frame anchors |
| `image/src/model/animation.ts` | Editable model, browser geometry and frame anchors |
| `image/src/model/compose-parts.ts` | Editable model, browser geometry and frame anchors |
| `image/src/model/frame-anchor.ts` | Editable model, browser geometry and frame anchors |
| `image/src/model/ie-direction.ts` | Editable model, browser geometry and frame anchors |
| `image/src/palette/creature-colors.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/palette/default-palette.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/palette/pal.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/png/apng.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/png/chunk.ts` | Host PNG codec or palette quantization used by export and thumbnails |
| `image/src/png/decode.ts` | Host PNG codec or palette quantization used by export and thumbnails |
| `image/src/png/encode.ts` | Host PNG codec or palette quantization used by export and thumbnails |
| `image/src/pvrz/bc.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/pvrz/container.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/pvrz/resource.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/pvrz/texture.ts` | Image core facade, format types or palette/resource metadata |
| `image/src/quantize/median-cut.ts` | Host PNG codec or palette quantization used by export and thumbnails |

## Consumers

All tracked references, including test/configuration and documentation references:

```text
./image/vitest.config.ts:9:            "@bgforge/image": path.resolve(import.meta.dirname, "./src/index.ts"),
./image/tsconfig.json:8:        "paths": { "@bgforge/image": ["./src/index.ts"], "@bgforge/binary/core": ["../binary/src/core/index.ts"] }
./image/test/public-api.test.ts:2: * Pins the public surface of @bgforge/image against the symbols its actual consumers import: the VS Code
./image/test/public-api.test.ts:12:import * as image from "@bgforge/image";
./image/test/public-api.test.ts:31:} from "@bgforge/image";
./image/test/public-api.test.ts:178:describe("@bgforge/image public API", () => {
./image/test/png-encode.test.ts:3:import { emptyPalette } from "@bgforge/image";
./image/test/png-directory.test.ts:9:} from "@bgforge/image";
./image/test/png-decode.test.ts:3:import { emptyPalette } from "@bgforge/image";
./image/test/png-chunk.test.ts:2:import { emptyPalette } from "@bgforge/image";
./image/test/palette.test.ts:2:import { parsePal, serializePal, DEFAULT_FALLOUT_PALETTE } from "@bgforge/image";
./image/test/model.test.ts:2:import { FRM_FACINGS, emptyPalette } from "@bgforge/image";
./image/test/manifest.test.ts:2:import { type IndexedAnimation } from "@bgforge/image";
./image/test/load.test.ts:3:import { loadImage } from "@bgforge/image";
./image/test/frm-split.test.ts:13:} from "@bgforge/image";
./image/test/frm-roundtrip.test.ts:4:import { parseFrm, serializeFrm } from "@bgforge/image";
./image/test/frm-parse.test.ts:3:import { type IndexedAnimation, FRM_FACINGS, emptyPalette, parseFrm, serializeFrm } from "@bgforge/image";
./image/test/bam-roundtrip.test.ts:3:import { parseBamV1, serializeBamV1 } from "@bgforge/image";
./image/test/frm-combine.test.ts:12:} from "@bgforge/image";
./image/test/bam-parse.test.ts:3:import { type IndexedAnimation, emptyPalette, parseBamV1, serializeBamV1 } from "@bgforge/image";
./image/test/bam-palette-alpha.test.ts:10:import { parseBamV1, serializeBamV1, type Rgba } from "@bgforge/image";
./image/test/convert.test.ts:12:} from "@bgforge/image";
./image/test/bam-pair.test.ts:12:} from "@bgforge/image";
./image/test/bam-fixtures.ts:7: * the same one their `@bgforge/image` imports already take.
./image/test/apng-io.test.ts:2:import { type IndexedAnimation, type Frame, emptyPalette, exportApngPerDirection } from "@bgforge/image";
./image/test/apng-encode.test.ts:2:import { emptyPalette } from "@bgforge/image";
./scripts/build-dev.sh:9:# @bgforge/image is source-consumed by the client (tsconfig + vitest aliases
./docs/architecture.md:72:(`@bgforge/binary-editor`, `@bgforge/binary`), the animation editor and gallery (`@bgforge/image`,
./docs/architecture.md:73:`@bgforge/animation`), the compiled-script views (`compilers/ssl` in `client/src/int-editor/`, `compilers/bcs` in
./docs/architecture.md:120:| `image/`                             | `@bgforge/image`: Rust image adapters, image UI models and animation conversion - see [image/README.md](../image/README.md)                |
./docs/architecture.md:121:| `animation/`                         | `@bgforge/animation`: IE animation-set resolution and conversion - see [animation/README.md](../animation/README.md)                       |
./scripts/bench-thumbnails.mts:9: * the `paths` entry that resolves `@bgforge/image` to source, and without it tsx resolves the package name to
./image/package.json:2:    "name": "@bgforge/image",
./image/README.md:1:# @bgforge/image
./image/README.md:59:Three Buffer-free subpaths are safe for browser bundles: `@bgforge/image/frame-anchor`,
./image/README.md:60:`@bgforge/image/ie-direction` and `@bgforge/image/compose-parts`. The `exports` field of `package.json` names their
./client/vitest.config.mts:34:            // Subpath before the barrel, for the reason spelled out for @bgforge/image below.
./client/vitest.config.mts:35:            "@bgforge/animation/group-labels": path.resolve(import.meta.dirname, "../animation/src/group-labels.ts"),
./client/vitest.config.mts:36:            "@bgforge/animation": path.resolve(import.meta.dirname, "../animation/src/index.ts"),
./client/vitest.config.mts:38:            // Subpath before the barrel, for the reason spelled out for @bgforge/image below.
./client/vitest.config.mts:41:            // The webview's browser-safe subpath before the barrel, for the reason spelled out for @bgforge/image
./client/vitest.config.mts:49:            // with `key + "/"`, so "@bgforge/image" would otherwise capture them and rewrite to a bad
./client/vitest.config.mts:52:            "@bgforge/image/frame-anchor": path.resolve(import.meta.dirname, "../image/src/model/frame-anchor.ts"),
./client/vitest.config.mts:53:            "@bgforge/image/ie-direction": path.resolve(import.meta.dirname, "../image/src/model/ie-direction.ts"),
./client/vitest.config.mts:54:            "@bgforge/image/compose-parts": path.resolve(import.meta.dirname, "../image/src/model/compose-parts.ts"),
./client/vitest.config.mts:55:            "@bgforge/image/internal": path.resolve(import.meta.dirname, "../image/src/internal.ts"),
./client/vitest.config.mts:56:            "@bgforge/image": path.resolve(import.meta.dirname, "../image/src/index.ts"),
./client/tsconfig.json:15:            "@bgforge/animation": ["../animation/src/index.ts"],
./client/tsconfig.json:16:            "@bgforge/animation/group-labels": ["../animation/src/group-labels.ts"],
./client/tsconfig.json:21:            "@bgforge/image": ["../image/src/index.ts"],
./client/tsconfig.json:22:            "@bgforge/image/internal": ["../image/src/internal.ts"],
./client/tsconfig.json:23:            "@bgforge/image/frame-anchor": ["../image/src/model/frame-anchor.ts"],
./client/tsconfig.json:24:            "@bgforge/image/ie-direction": ["../image/src/model/ie-direction.ts"],
./client/tsconfig.json:25:            "@bgforge/image/compose-parts": ["../image/src/model/compose-parts.ts"],
./image/test/convert-to-frm.test.ts:13:} from "@bgforge/image";
./image/test/convert-palette-remap.test.ts:2:import { DEFAULT_FALLOUT_PALETTE, emptyPalette, type IndexedAnimation, type Frame, type Rgba } from "@bgforge/image";
./image/test/convert-to-bam.test.ts:12:} from "@bgforge/image";
./image/test/convert-loss-report.test.ts:2:import { LossReport } from "@bgforge/image";
./image/test/bamc.test.ts:3:import { isBamc, decodeBamc, encodeBamc, parseBamV1, serializeBamV1, emptyPalette } from "@bgforge/image";
./binary-editor/test/harness/tsconfig.json:17:            "@bgforge/image": ["../../../image/src/index.ts"],
./binary-editor/test/harness/tsconfig.json:18:            "@bgforge/image/frame-anchor": ["../../../image/src/model/frame-anchor.ts"],
./binary-editor/test/harness/tsconfig.json:19:            "@bgforge/image/ie-direction": ["../../../image/src/model/ie-direction.ts"]
./binary-editor/test/harness/render-resource-picker.mts:22:// By path, like the client imports below: `@bgforge/image` is not a dependency of THIS package, and the
./binary-editor/test/harness/render-resource-picker.mts:85: * lives in `client/`, a CommonJS package, and the ESM-only `@bgforge/image` it imports cannot be required from
./animation/vitest.config.ts:10:            "@bgforge/animation": path.resolve(import.meta.dirname, "./src/index.ts"),
./animation/vitest.config.ts:14:            "@bgforge/image/ie-direction": path.resolve(import.meta.dirname, "../image/src/model/ie-direction.ts"),
./animation/vitest.config.ts:15:            "@bgforge/image/internal": path.resolve(import.meta.dirname, "../image/src/internal.ts"),
./animation/vitest.config.ts:16:            "@bgforge/image": path.resolve(import.meta.dirname, "../image/src/index.ts"),
./animation/tsdown.config.ts:5:    // the barrel reaches @bgforge/image's Node-only codecs through the stance reader - so a browser bundle
./animation/tsconfig.json:9:            "@bgforge/animation": ["./src/index.ts"],
./animation/tsconfig.json:13:            "@bgforge/image": ["../image/src/index.ts"],
./animation/tsconfig.json:14:            "@bgforge/image/internal": ["../image/src/internal.ts"],
./animation/tsconfig.json:15:            "@bgforge/image/frame-anchor": ["../image/src/model/frame-anchor.ts"],
./animation/tsconfig.json:16:            "@bgforge/image/ie-direction": ["../image/src/model/ie-direction.ts"]
./animation/src/set-stances.ts:8:import { isBamV2, readBamV1Tables } from "@bgforge/image";
./animation/src/set-stances.ts:14:} from "@bgforge/image/ie-direction";
./animation/test/tools/anim-probe.ts:32:import type { SequenceShape } from "@bgforge/image/ie-direction";
./animation/test/set-manifest.test.ts:2:import { readSetManifest, writeSetManifest, type SetManifestV1 } from "@bgforge/animation";
./animation/src/neutral/write.ts:22:} from "@bgforge/image";
./animation/src/neutral/write.ts:25:import { modelInput, packArtifacts, unpackArtifacts } from "@bgforge/image/internal";
./animation/test/public-api.test.ts:2: * Pins the public surface of @bgforge/animation against the symbols its actual consumer imports: the VS Code
./animation/test/public-api.test.ts:10:import * as animation from "@bgforge/animation";
./animation/test/public-api.test.ts:26:} from "@bgforge/animation";
./animation/test/public-api.test.ts:116:describe("@bgforge/animation public API", () => {
./animation/src/neutral/model.ts:24:import { type Animation, type Facing } from "@bgforge/image";
./animation/test/neutral-round-trip.test.ts:13:} from "@bgforge/image";
./animation/src/io/set-manifest.ts:4: * The per-animation manifest in `@bgforge/image` describes one file's frames and sequences; this one sits a
./animation/src/index.ts:10: * `ieGroups` is not here either: it has its own `@bgforge/animation/group-labels` entry point, because
./animation/test/ie-resources-animation-bands.test.ts:1:import type { Facing } from "@bgforge/image";
./animation/src/group-labels.ts:13:import { type IeScheme } from "@bgforge/image/ie-direction";
./animation/test/ie-game-fixtures.ts:15:import { type Facing } from "@bgforge/image";
./animation/test/group-labels.test.ts:2:import { type IeScheme } from "@bgforge/image/ie-direction";
./animation/src/core-set.ts:16:} from "@bgforge/image";
./animation/src/core-set.ts:24:} from "@bgforge/image/internal";
./animation/test/fallout-installed-parity.test.ts:1:import { FRM_FACINGS, parseFrm } from "@bgforge/image";
./animation/test/core-v2-sets.test.ts:3:import { serializeBamV2, decodeBamV2Core, parseBamV1, type RgbaAnimation } from "@bgforge/image";
./animation/src/convert/target.ts:9:import { type Facing, FRM_FACINGS, ieFacingsForStride, mirrorFacing } from "@bgforge/image";
./animation/package.json:2:    "name": "@bgforge/animation",
./animation/package.json:47:        "@bgforge/image": "workspace:*"
./animation/src/convert/plan.ts:2:import type { LossReport } from "@bgforge/image";
./animation/test/core-neutral-parity.test.ts:2:import { composeParts, isRgbaAnimation } from "@bgforge/image";
./animation/README.md:1:# @bgforge/animation
./animation/README.md:23:`@bgforge/animation/group-labels` is a Buffer/zlib-free subpath holding the naming vocabulary for the direction
./animation/README.md:25:point because the animation editor's webview needs it too, and the barrel reaches `@bgforge/image`'s Node-only
./animation/src/convert/convert.ts:13:import { type LossReport, type UnevenRotations } from "@bgforge/image";
./animation/test/core-conversion-parity.test.ts:1:import { loadImage } from "@bgforge/image";
./animation/test/core-bands-parity.test.ts:3:import { readBamV1Tables } from "@bgforge/image";
./animation/test/convert-notes.test.ts:1:import { type Facing, LossReport } from "@bgforge/image";
./animation/test/convert-set.test.ts:10:} from "@bgforge/image";
./animation/src/animation-schemes/bands.ts:14:import { type IeDirectionSlot, type IeScheme } from "@bgforge/image/ie-direction";
./client/package.json:18:        "@bgforge/animation": "workspace:*",
./client/package.json:22:        "@bgforge/image": "workspace:*",
./client/test/image-fixtures.ts:2: * Real images, built through `@bgforge/image`'s own writers rather than typed by hand.
./client/test/image-fixtures.ts:17:} from "@bgforge/image";
./client/test/image-editor/view-wire-roundtrip.test.ts:2:import { serializeFrm } from "@bgforge/image";
./client/test/image-editor/stance-model.test.ts:6: * half of that (a member the game cannot serve at all) is stanceIo's, and tested with it in @bgforge/animation.
./client/test/image-editor/stance-model.test.ts:10:import { type SetStance, stanceIo } from "@bgforge/animation";
./client/test/image-editor/stance-model.test.ts:11:import { type Frame, type IndexedAnimation, type Rgba, serializeBamV1, serializeBamV2 } from "@bgforge/image";
./client/test/image-editor/sidecar.test.ts:2:import { DEFAULT_FALLOUT_PALETTE } from "@bgforge/image";
./client/src/image-editor/webview/save-as-options.ts:12:import type { SourceFormat } from "@bgforge/image";
./client/test/image-editor/set-provider.test.ts:12:import { type AnimationSet, type StanceIo } from "@bgforge/animation";
./client/test/image-editor/set-provider.test.ts:13:import { parseBamV1 } from "@bgforge/image";
./client/test/image-editor/set-open.test.ts:10:import { type AnimationSet, type StanceIo } from "@bgforge/animation";
./client/test/image-editor/set-open.test.ts:12:import { type Frame, type IndexedAnimation, type Rgba, parseBamV1, serializeBamV1 } from "@bgforge/image";
./client/test/image-editor/set-export.test.ts:11:} from "@bgforge/image";
./client/test/image-editor/set-export.test.ts:12:import { readSetManifest } from "@bgforge/animation";
./client/test/image-editor/set-document.test.ts:2:import { type AnimationSet, type StanceIo, sectionOptions } from "@bgforge/animation";
./client/test/image-editor/set-document.test.ts:3:import { type Frame, type IndexedAnimation, type Rgba, encodeBamc, serializeBamV1 } from "@bgforge/image";
./client/test/image-editor/set-document.test.ts:6:import { ieFacingsForStride } from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/render/naming.ts:1:import { decodeActionCode } from "@bgforge/animation/group-labels";
./client/src/image-editor/webview/render/naming.ts:2:import type { SourceFormat } from "@bgforge/image";
./client/src/image-editor/webview/render/naming.ts:3:import type { IeScheme } from "@bgforge/image/ie-direction";
./client/test/image-editor/save-shape.test.ts:10:import { FRM_FACINGS, type Facing } from "@bgforge/image";
./client/test/image-editor/save-shape.test.ts:11:import { ieFacingsForStride } from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/render/indexed-to-rgba.ts:1:import type { Rgba } from "@bgforge/image";
./client/test/image-editor/save-flow.test.ts:11:import { type AnimationSet, type StanceIo } from "@bgforge/animation";
./client/test/image-editor/save-flow.test.ts:21:} from "@bgforge/image";
./client/src/image-editor/webview/render/cycle-grouping.ts:8: * lives in the library (@bgforge/image/ie-direction), where the BAM parser resolves meta.directionLayout
./client/src/image-editor/webview/render/cycle-grouping.ts:9: * from it; the block NAMES live in @bgforge/animation/group-labels, which the set browser needs too. This
./client/src/image-editor/webview/render/cycle-grouping.ts:12:import { ieBlockSize, type IeScheme } from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/render/cycle-grouping.ts:13:import { type IeGroup, blockLabel } from "@bgforge/animation/group-labels";
./client/src/image-editor/webview/render/cycle-grouping.ts:85: * `@bgforge/animation` drops one on exactly that, and both of this editor's block pickers share this so
./client/test/image-editor/save-as.test.ts:3:import { type IndexedAnimation, LossReport } from "@bgforge/image";
./client/src/image-editor/webview/render/compass-layout.ts:1:import type { Facing } from "@bgforge/image";
./client/src/image-editor/webview/render/compass-layout.ts:2:// The pure subpath, not the "@bgforge/image" barrel: the barrel's png/bamc codecs need Buffer/zlib and
./client/src/image-editor/webview/render/compass-layout.ts:4:import { cycleDrawsArt } from "@bgforge/image/compose-parts";
./client/src/image-editor/webview/render/compass-layout.ts:10:} from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/render/compass-layout.ts:11:import type { IeGroup } from "@bgforge/animation/group-labels";
./client/src/image-editor/webview/render/compass-layout.ts:292: * Rose tiles for one direction block of an IE-interpreted untagged BAM (@bgforge/image/ie-direction).
./client/test/image-editor/rgba-document.test.ts:9:} from "@bgforge/image";
./client/test/image-editor/restore-backup.test.ts:10:import { combineIeBamPair, serializeBamV1, serializeFrm, serializePal, type Rgba } from "@bgforge/image";
./client/src/image-editor/webview/render/animation-facts.ts:16:import { IE_STRIDE, IE_WEST_SLOTS, ieBlockSize } from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/render/anchor.ts:1:import type { SourceFormat } from "@bgforge/image";
./client/src/image-editor/webview/render/anchor.ts:2:// Import the pure anchor helper from its dedicated subpath, NOT the "@bgforge/image" barrel: the barrel
./client/src/image-editor/webview/render/anchor.ts:4:import { offsetToAnchor } from "@bgforge/image/frame-anchor";
./client/src/image-editor/webview/render/anchor.ts:11: * in @bgforge/image.
./client/test/image-editor/lazy-frames.test.ts:8:import { serializeFrm } from "@bgforge/image";
./client/src/image-editor/webview/messages.ts:1:import type { AnimationMeta, Facing, Rgba, SourceFormat } from "@bgforge/image";
./client/src/image-editor/webview/messages.ts:2:import type { IeScheme } from "@bgforge/image/ie-direction";
./client/test/image-editor/init-liveness.test.ts:12:import { serializeBamV1, serializeFrm } from "@bgforge/image";
./client/test/image-editor/indexed-to-rgba.test.ts:2:import type { Rgba } from "@bgforge/image";
./client/test/image-editor/game-resource-pair.test.ts:12:import { combineIeBamPair, serializeBamV1 } from "@bgforge/image";
./client/test/image-editor/fr-split-save.test.ts:16:} from "@bgforge/image";
./client/src/image-editor/webview/components/Toolbar.svelte:4:    import type { SourceFormat } from "@bgforge/image";
./client/test/image-editor/fixtures.ts:8:} from "@bgforge/image";
./client/src/image-editor/webview/components/SequenceTile.svelte:2:    import type { Facing } from "@bgforge/image";
./client/test/image-editor/fgimg-cli.test.ts:14:} from "@bgforge/image";
./client/test/image-editor/fgimg-cli.test.ts:15:import { createAnimationIndexResolver, drawnArmourLevels, setMembers } from "@bgforge/animation";
./client/test/image-editor/external-palette-undo.test.ts:2:import { serializeFrm, serializePal, type Rgba } from "@bgforge/image";
./client/test/image-editor/export-actions.test.ts:9:} from "@bgforge/image";
./client/src/image-editor/webview/components/LayoutModeControls.svelte:2:    import type { IeScheme } from "@bgforge/image/ie-direction";
./client/src/image-editor/webview/components/LayoutModeControls.svelte:5:    import type { IeGroup } from "@bgforge/animation/group-labels";
./client/test/image-editor/document-model.test.ts:10:} from "@bgforge/image";
./client/src/image-editor/webview/components/FrameCanvas.svelte:2:    import type { Rgba, SourceFormat } from "@bgforge/image";
./client/test/image-editor/cycle-grouping.test.ts:61:// The block NAMES moved to @bgforge/animation with the set browser that also needs them; they are
./client/test/image-editor/cycle-grouping.test.ts:85:     * stance reader in `@bgforge/animation` drops it on exactly that. Offering it here handed the reader
./client/src/image-editor/export-actions.ts:19:} from "@bgforge/image";
./client/src/image-editor/export-actions.ts:24: * Maps the relative-path Map exported by @bgforge/image onto absolute writes under destDir. Both
./client/test/image-editor/creature-colours.test.ts:11:import { type Rgba, parseBamV1, serializeBamV1 } from "@bgforge/image";
./client/src/image-editor/webview/components/App.svelte:35:    import { ieGroups } from "@bgforge/animation/group-labels";
./client/test/image-editor/conversion.test.ts:10:import { type AnimationSet, type StanceIo } from "@bgforge/animation";
./client/test/image-editor/conversion.test.ts:11:import { type Frame, type IndexedAnimation, type Rgba, parseBamV1, parseFrm, serializeBamV1 } from "@bgforge/image";
./client/src/image-editor/document.ts:26:} from "@bgforge/image";
./client/src/image-editor/document.ts:31:import { type AnimationSet, animationIdHex, replacementPaletteNames, setTitle } from "@bgforge/animation";
./client/src/image-editor/stance-model.ts:8:import { type StanceIo, composeSetMember } from "@bgforge/animation";
./client/src/image-editor/stance-model.ts:9:import { isBamV2, decodeBamV2Core, isRgbaAnimation } from "@bgforge/image";
./client/test/image-editor/compass-layout.test.ts:2:import { FRM_FACINGS, type Facing } from "@bgforge/image";
./client/test/image-editor/compass-layout.test.ts:3:import { type IeDirectionAnalysis, interpretIeDirections } from "@bgforge/image/ie-direction";
./client/src/image-editor/document-model.ts:34:} from "@bgforge/image";
./client/test/image-editor/bam-v2-save.test.ts:8:import { decodeBamV2, serializeBamV1, serializeBamV2, type RgbaAnimation } from "@bgforge/image";
./client/src/image-editor/sidecar.ts:2:import { DEFAULT_FALLOUT_PALETTE, type Rgba, type SourceFormat } from "@bgforge/image";
./client/src/image-editor/conversion.ts:24:} from "@bgforge/animation";
./client/src/image-editor/conversion.ts:25:import { type Facing, type UnevenRotations } from "@bgforge/image";
./client/test/image-editor/animation-facts.test.ts:5:import { familyDescription, sectionLabel } from "@bgforge/animation";
./client/test/image-editor/animation-facts.test.ts:6:import { ieFacingsForStride } from "@bgforge/image/ie-direction";
./client/src/image-editor/set-document.ts:14:import { type Facing, isBamc } from "@bgforge/image";
./client/src/image-editor/set-document.ts:34:} from "@bgforge/animation";
./client/src/image-editor/set-document.ts:35:import { type IeScheme, IE_STRIDE, IE_WEST_SLOTS, ieBlockSize, ieFacingsForStride } from "@bgforge/image/ie-direction";
./client/src/image-editor/save.ts:2:import { type BamV2PageWrite, pvrzResourceName } from "@bgforge/image";
./client/test/image-editor/anchor.test.ts:2:import { type IndexedAnimation, convertToFrm, emptyPalette } from "@bgforge/image";
./client/src/image-editor/save-flow.ts:23:} from "@bgforge/image";
./client/src/image-editor/save-flow.ts:24:import { ieSchemeOf } from "@bgforge/image/ie-direction";
./client/src/image-editor/save-flow.ts:32:} from "@bgforge/animation";
./client/src/image-editor/save-flow.ts:33:import { ieGroups } from "@bgforge/animation/group-labels";
./client/test/ie-resources-thumbnails.test.ts:7:import { type IndexedAnimation, serializeBamV1 } from "@bgforge/image";
./client/src/image-editor/save-as.ts:2:import { type IndexedAnimation, type LossReport, convertToFrm, frmDirectionMode } from "@bgforge/image";
./client/src/image-editor/save-as.ts:3:import { ieBlockSize } from "@bgforge/image/ie-direction";
./client/test/ie-resources-open-set.test.ts:7:import type { AnimationSet } from "@bgforge/animation";
./client/src/ie-resources/creature-index.ts:10:import { type CreatureColors, CREATURE_RANGES, creatureColorsAt } from "@bgforge/image";
./client/src/ie-resources/creature-index.ts:12:import { type GameHandle, type GameSource, readIdsCodes } from "@bgforge/animation";
./client/src/ie-resources/thumbnails.ts:22:} from "@bgforge/image";
./client/src/image-editor/pvrz-resolver.ts:1:import { type PvrzResolver, pvrzResourceName } from "@bgforge/image";
./client/src/image-editor/provider.ts:3:import { type Rgba, applyCreatureCore as applyCreatureColors, isRgbaAnimation, prepareFrmPixels } from "@bgforge/image";
./client/src/image-editor/provider.ts:25:import { type AnimationSet, animationIdHex, setTitle } from "@bgforge/animation";
./client/src/image-editor/provider.ts:149: * `@bgforge/image` is a pure, fast in-process library - no worker thread is needed, and the
./client/src/ie-resources/register.ts:40:import { type AnimationIndexResolver, createAnimationIndexResolver } from "@bgforge/animation";
./client/src/image-editor/ie-pair.ts:8: * `combineIeBamPair` (@bgforge/image), since any stem may happen to end in "e".
./client/src/ie-resources/open-set.ts:2:import { type AnimationIndexResolver, setTitle } from "@bgforge/animation";
./client/src/gallery/worker.ts:11:import { createPvrzCoreCache as createPvrzPageCache } from "@bgforge/image";
./client/src/ie-resources/game-lookups.ts:3:import { parseGradientCore as parseGradientTable, type Rgba } from "@bgforge/image";
./client/test/gallery-worker-core.test.ts:9:import { createPvrzPageCache } from "@bgforge/image";
./client/src/gallery/worker-core.ts:12:import { pvrzResourceName, type PvrzPageCache, type PvrzResolver } from "@bgforge/image";
./client/test/gallery-corpus.test.ts:11:import { pvrzResourceName } from "@bgforge/image";
./client/src/gallery/webview/messages.ts:9:import type { SetTile } from "@bgforge/animation";
./client/src/gallery/webview/messages.ts:26: * Declared beside the code that builds it (`@bgforge/animation`'s `setTile`) rather than here, so the
./client/src/gallery/webview/messages.ts:29:export type { SetTile } from "@bgforge/animation";
./client/src/gallery/register.ts:28:import { type AnimationIndexResolver, setTiles, stanceIo } from "@bgforge/animation";
./client/src/extension.ts:25:import { warmImageCore } from "@bgforge/image";
./client/src/binary-editor/provider.ts:4:import { pvrzResourceName } from "@bgforge/image";
./animation/src/animation-schemes/part-tables.ts:9:import type { SequenceShape } from "@bgforge/image/ie-direction";
```
