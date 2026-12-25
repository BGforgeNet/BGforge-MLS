/** The four bytes at `start` as a signature string, one code point per byte; a byte past the end reads as zero. */
export function tag(bytes: Uint8Array, start: number): string {
    return String.fromCodePoint(bytes[start] ?? 0, bytes[start + 1] ?? 0, bytes[start + 2] ?? 0, bytes[start + 3] ?? 0);
}
