# Infinity Engine images and animation sets

Library for resolving Infinity Engine animation sets: which animations a game declares, which files each
one draws, how a file's cycles band into directions, and how a character set's facets (race, gender,
class, armour, action) resolve. Backs the animation editor in `client/src/image-editor/` and the image
gallery in `client/src/gallery/`.

`image-ie` owns BAM, BAM v2, BMP, PVRZ and animation-set semantics. The image formats and host boundary are
described in [image-core](../image-core/README.md). Set adapters and browser labels live in
`binary-editor/src/animation/`, exposed through `@bgforge/binary-editor/animation`.

## Entry points

The barrel exports only what a consumer outside this package reaches. Declarations, fallback tables, member
resolution, stance interpretation, neutral set documents and model conversion run in the Rust image core.
TypeScript owns resource I/O, caches, byte adapters and editor presentation. `binary-editor/src/animation/index.ts` is the host export list,
and `binary-editor/test/animation/public-api.test.ts` pins it.
It covers the game's animation index, reading one set's members, stances and neutral model out of an install, and
converting a set into a target's profile.

BAM v2 members resolve their PVRZ pages through `StanceIo.readPage`. Multipart pictures support indexed and
true-colour parts, including partial pictures when a part cannot be read. Source-owned set documents retain
unchanged BAM and PVRZ bytes; changed v2 pixels require explicit page allocation.

`@bgforge/binary-editor/animation/group-labels` is a Buffer/zlib-free subpath holding the naming vocabulary for the direction
blocks a packed IE animation file holds; `binary-editor/src/animation/group-labels.ts` is its export list. It is split from the main entry
point because the animation editor's webview needs it too, and the barrel reaches `@bgforge/binary-editor/image`'s Node-only
codecs through the stance reader, which fails to build - or fails at load - in a browser bundle.

## Development

Tests: `pnpm test:project binary-editor-animation` from the repository root.

Install checks use `BGFORGE_IE_GAME` and `BGFORGE_IE_GAME_CLASSIC`. Independent parity checks also use
`BGFORGE_ANIMATION_REFERENCE`, a separately built reference bundle exposing the original public surface plus
`buildAnimationIndex`, `tableForFlavour`, `parseAnimationIni` and `writeNeutralSet`. Those parity checks skip when
the reference bundle is absent; public API and native boundary checks still run. Fallout archive checks use
`BGFORGE_FALLOUT_GAME` and `BGFORGE_DAT_MODULE` for the generated archive binding. Corpus runs use
`BGFORGE_EXTERNAL_READONLY=1`.
