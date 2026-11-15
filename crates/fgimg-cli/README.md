# fgimg

Native image and animation commands over the shared Rust image codecs. No external
runtime is required.

## Install

Download a binary and `SHA256SUMS` from an
[`fgimg/vX.Y.Z` release](https://github.com/BGforgeNet/BGforge-MLS/releases?q=fgimg%2F).
Choose `fgimg` for Linux x64, `fgimg-arm64` for Linux arm64, `fgimg-macos` for either Mac architecture,
or `fgimg.exe` for Windows x64. Compare the download's SHA-256 with its entry in `SHA256SUMS`:
`sha256sum fgimg` on Linux, `shasum -a 256 fgimg-macos` on macOS, or
`Get-FileHash .\fgimg.exe -Algorithm SHA256` in PowerShell. On Linux and macOS, run
`chmod +x` on the downloaded file, then rename it to `fgimg` and put it on your PATH.

Windows may show a SmartScreen warning because the binary is unsigned. After checking the checksum and
download source, use **More info**, then **Run anyway**, if those options are available. If Windows blocks
the download, open the file's **Properties** and select **Unblock** before running it from a terminal.

macOS may block the unsigned download at first launch. After checking the checksum and download source,
attempt to run it, then open **System Settings > Privacy & Security** and select **Open Anyway** for the
blocked binary. Confirm the prompt, then run it again from a terminal.

To build from source, follow the [repository prerequisites](../../docs/development.md), then run
`cargo build --release -p fgimg-cli`; the binary is `target/release/fgimg`.

## Commands

```text
fgimg inspect INPUT [--game GAME] [--json]
fgimg inspect --game GAME [--json]
fgimg validate INPUT [--game GAME] [--json]
fgimg export INPUT DIRECTORY [--game GAME] [--json]
fgimg export-set GAME FLAVOUR HEX-ID DIRECTORY [--json]
fgimg import DIRECTORY frm|fr0-fr5|bam|bamc|bamv2 OUTPUT [--json]
fgimg convert INPUT frm|bam|bamc|bamv2 OUTPUT [--json]
fgimg compose frm OUTPUT PART0 PART1 PART2 PART3 PART4 PART5 [--json]
fgimg compose bam OUTPUT BASE EAST [--json]
fgimg split frm INPUT STEM [--json]
fgimg split bam INPUT BASE EAST [--json]
```

`inspect` identifies FRM, BAM v1/BAMC/v2, PNG, BMP, PAL and PVRZ. It reports
frames, cycles, palettes and diagnostics. `validate` exits with failure for any
diagnostic. Interchange directories are also accepted. `--help` and `--version`
write to stdout. Results use JSON, indented unless `--json` is given. Errors go
to stderr; failures exit with status 1. Commands never prompt or emit colour.

`export` writes the [animation interchange format](../../binary-editor/src/image/io/manifest.ts):
`manifest.json` and indexed or RGBA PNGs in sequence directories. Ordinary exports keep the exact
v1 bytes when the cycles name every frame once, in table order, and every frame has nonzero geometry.
Version 2 keeps a frame table for shared, unused or reordered frames, missing cycle references, and zero-size frame geometry without a PNG,
preserves palette alpha through PNG tRNS, and stores the palette in the manifest only when there
are no frame PNGs. Both versions import. The shared
exporter is also used by the editor. `export-set` reads an IE install through the
shared session and archive layer. Supply the game flavour (for example `bgee` or
`tob`) and hexadecimal animation id. It writes [set.json v1](../../binary-editor/src/animation/io/set-manifest.ts)
and one interchange directory per member and armour variant. Missing members
cause failure.

`probe GAME FLAVOUR QUERY ARG...` reports set declarations, members, cycle tables and stances, INI data,
resource existence or matching BAM names. QUERY is `set`, `members`, `cycles`, `ini`, `exists` or `files`.
Set queries accept hexadecimal IDs or name fragments. `bench SAMPLES BAM...` reports native table,
one-frame and four-frame decode ratios against a full decode. Both commands read their inputs without writing them.

`--game` reads an animation from its install namespace: a BAM resource name for IE
or a relative archive path for Fallout. `inspect --game GAME` lists animation resource
paths. IE uses the existing session and KEY/BIF/override reader. Fallout uses
`dat3-core` for DAT files, configured master/critter archives, the high-resolution
archive, consecutive numbered patches and configured loose patch directories.

`import` accepts either an animation or set directory. For a set, OUTPUT is a new
directory. For one animation, OUTPUT is a new file, except `fr0-fr5`, where it is
a stem for six files. BAM v2 writes new `MOSNNNN.PVRZ` pages beside the BAM, starting
at page zero; a set allocates disjoint pages to its members. Existing destinations
are refused, except a single BAM v2 import may replace an existing BAM v2. With that original
and its PVRZ pages available, equal decoded frames keep their original BC1/BC3 blocks and page
layout; only changed frames use fresh BC3 pages above the original page range. Fresh v2 imports
report BC3 compression in losses. Parent directories must exist. A failed multi-file write can leave
partial output; remove those files before retrying.

FRM output requires six equal-length indexed cycles and transparency at index zero.
FRM stores PNG indices; its colours come from the game's palette. BAM v1/BAMC requires indexed
pixels. BAM v2 accepts indexed or RGBA pixels and uses lossy BC3 compression.
Interchange retains sequence content, offsets and playback metadata; it does not
retain container padding or compression choices.
Version 2 preserves shared, unused and reordered table frames and exact cycle entries. It carries
out-of-range cycle entries and zero-size frames without inventing PNGs.
Palette alpha survives through tRNS and the manifest's transparentAlpha; transparentIndex
stays authoritative. Empty animations carry their palette in the manifest. An exhaustive
install test reports any remaining refusals or content changes.

`convert` uses the neutral conversion planner and returns a loss report. Declared
FRM directions and a detected single IE8 block are interpreted; other inputs keep
ordered cycles. Missing target directions are refused. FRM conversion requires the
Fallout palette. Palette quantization and remapping are not available in the native
core. No action semantics are inferred from a lone file.

`compose frm` accepts `-` for an absent direction. `split bam` and `compose bam`
use eight-direction blocks with five base slots and three eastern slots.

Run `cargo test -p fgimg-cli`. Set `BGFORGE_IMAGE_TEST_OUTPUT` to an absolute
scratch directory to select the output root. Install tests additionally require
`BGFORGE_IE_GAME`; they only read the game install. `BGFORGE_FALLOUT_GAME` enables
the Fallout DAT and loose-file checks.
