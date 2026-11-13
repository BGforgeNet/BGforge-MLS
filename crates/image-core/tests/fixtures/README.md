# PNG wire vector

The single-pixel RGBA PNG uses a manually encoded zlib stored block. The pixel is (1, 2, 3, 4),
preceded by filter byte zero. Its Adler-32 is 0x0019000b. Chunk CRCs use the standard library's
CRC-32 implementation, independently of the image codec. No image encoder produced the vector.
