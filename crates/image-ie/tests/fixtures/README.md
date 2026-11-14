# Independent byte fixtures

The hexadecimal files are hand-authored from the format layouts. No image writer produces them.

- raw-rle.bam.hex: two frames, raw and transparent-run encoded, signed centres, short BGRA palette with zero and partial alpha, one cycle and trailing bytes.
- rgb24.bmp.hex: a two-pixel padded bottom-up 24-bit bitmap with known RGB values.
- indexed4.bmp.hex: top-down padded rows, high-nibble-first indices and a short two-colour palette.
- bitfields32.bmp.hex: independently laid out BGRA bitfields with partial alpha.
- stored.bamc.hex: the hand-authored BAM inside a manually framed stored DEFLATE block and independently computed Adler-32 checksum. No compression writer produces this wrapper.

[The v2 tests](../v2.rs) define independent BC1/BC3 blocks and BAM v2 tables directly as bytes. They cover
colour and alpha interpolation, edge blocks, selected-page composition, damaged documents and explicit
page allocation without using a writer to construct the decode inputs.
