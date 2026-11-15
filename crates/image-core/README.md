# Image core and host adapters

Library for lossless parsing and serialising of Fallout FRM and Infinity Engine BAM animation
files - palette-indexed (FRM, BAM V1, BAMC) and true-colour (BAM V2) - with conversion between
them, PNG import/export and APNG export. Backs the image editor in `client/src/image-editor/`.

An `Animation` is a union of `IndexedAnimation` and `RgbaAnimation`; narrow with `isRgbaAnimation`,
or take `IndexedAnimation` to state that a consumer cannot handle true colour.

The Rust crates own the image formats. Host adapters and browser helpers live in
`binary-editor/src/image/` and are exposed through `@bgforge/binary-editor/image`.

FRM, FR0-FR5, PAL, APNG output and PNG-directory interchange use the Rust image core through
`@bgforge/binary/core`. `crates/image-core` owns the shared model, PNG bytes and owned frame packets;
`crates/image-fallout` owns Fallout frame and palette documents. Their `spec/` directories define file
identity, damaged-input diagnostics and write constraints. Unchanged document output preserves opaque
trailing bytes and inconsistent FRM area-size fields. Edited writes validate representable geometry.

The editor opens FRM and split-set tables before requesting selected frame batches.
FRM geometry and undo snapshots share reference-counted immutable sources; display messages never become editable pixels. Each output packet owns its bytes;
indexed samples remain indexed and palette bytes are sent once per revision. No shared memory is used.
PNG supports non-interlaced 8-bit indexed and RGBA images. Other depths, colour types and Adam7 remain
unsupported pixel projections. APNG is export-only. Ordinary exports keep the exact v1 manifest and PNG
bytes when the cycles name every frame once, in table order, and every frame has nonzero geometry.
[Version 2](spec/png.json) adds frame tables for shared, unused or reordered frames, missing cycle references and zero-size frames,
palette alpha through PNG tRNS, and a manifest palette only when no frame PNG exists. Both versions import.
TypeScript PNG encoding remains available to BAM thumbnails; the FRM thumbnail path uses the core.

The image editor's BAM v1/BAMC path, BMP previews and replacement palettes, and creature colours use
`crates/image-ie` through the same boundary. BAM sources retain their tables and one inflated BAMC
payload until disposal. The host reads geometry from an owned binary table packet and requests selected
frames under checked, read-only leases. Geometry and undo snapshots share immutable source handles.
Reading a frame's editable pixels makes one owned copy for that frame. Display messages and saves
copy their selected pixels into temporary owned buffers without materializing the document's frames.
The core retains the latest decoded batch per image; another selection replaces it, and disposal
releases it. Undo branches release their source references when discarded.
Pair composition and splitting also use the core; direction labels remain part of the shared image model.
Node hosts inflate BAMC with native zlib and transfer the original and inflated bytes to the core for
validation. Native callers retain Rust inflation. Full BAM reads return one owned packet with deferred
encoded spans; frame pixels remain independently editable even when source payloads overlap.

BMP decoding supports uncompressed 4/8/24/32-bit pixels and 32-bit bitfields. Unsupported pixel variants
open with diagnostics; an accessible indexed palette remains available independently. The host selects
each install's MPALETTE resource. The core decodes its gradient rows and applies the seven colour ranges.
Unchanged BAM saves retain all source bytes, including compressed wrappers and invalid references.
Edited output preserves representable BAM lookup values, including references past the frame table.
Operations that require drawable frames validate their references separately. Compatibility entry points
delegate to the core for animation conversion and other existing callers.

PVRZ BC1/BC3 pixels and BAM v2 tables, composition and writes also use `image-ie`. Page discovery is
separate from decode. The host resolves page resources and retains its page caches; thumbnails request
only the representative frame and its pages. Owned ART1 bundles carry page bytes and IMG1 frame packets.
BAM v2 editor documents retain decoded frames in the core. A composed image retains one immutable source packet;
display copies only requested spans under a checked lease. Multipart composition takes native source handles.
Source diagnostics stay beside an opened document, including missing pages and unreadable frames.
Unchanged BAM and page bytes are retained verbatim. Pixel edits repack BC3 pages with an explicit base
page allocation; unchanged frames retain their BC1/BC3 blocks and original pages, including on PNG
re-import over the original document. The core never guesses which page numbers are free. The host owns backups and writes.

## Entry points

`binary-editor/src/image/index.ts` is the host export list and the source of truth. It holds the parsers and serialisers per format
(FRM, BAM V1, BAMC, and BAM V2 in two phases: the structure names the PVRZ pages, the caller fetches them, and a
`PvrzResolver` hands them back), the PNG codec, palette handling, the conversions between formats and colour models
(lossy steps are collected in a `LossReport`), and the PNG-directory and APNG exports. `loadImage(bytes, name)` sniffs
BAM/BAMC by signature and FRM by filename; it refuses BAM V2, whose frames it cannot fetch.

Three Buffer-free subpaths are safe for browser bundles: `@bgforge/binary-editor/image/frame-anchor`,
`@bgforge/binary-editor/image/ie-direction` and `@bgforge/binary-editor/image/compose-parts`. The `exports` field of `binary-editor/package.json` names their
files.

## Development

Rust tests: `cargo test -p image-core -p image-fallout -p image-ie`.
Host behaviour tests: `pnpm test:project binary-editor-image` from the repository root.
