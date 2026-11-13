/** Owned ART1 transport for named byte outputs. Names are map keys, not filesystem paths. */
export function packArtifacts(files: ReadonlyMap<string, Uint8Array>): Uint8Array {
    const encoder = new TextEncoder();
    const entries = [...files].map(([name, bytes]) => ({ name: encoder.encode(name), bytes }));
    const out = new Uint8Array(entries.reduce((n, e) => n + 8 + e.name.length + e.bytes.length, 8));
    out.set([65, 82, 84, 49]);
    const view = new DataView(out.buffer);
    view.setUint32(4, entries.length, true);
    let at = 8;
    for (const e of entries) {
        view.setUint32(at, e.name.length, true);
        view.setUint32(at + 4, e.bytes.length, true);
        at += 8;
        out.set(e.name, at);
        at += e.name.length;
        out.set(e.bytes, at);
        at += e.bytes.length;
    }
    return out;
}
export function unpackArtifacts(bytes: Uint8Array): Map<string, Uint8Array> {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (view.getUint32(0, true) !== 0x31545241) throw new Error("Invalid artifact packet");
    const files = new Map<string, Uint8Array>();
    const count = view.getUint32(4, true);
    const decoder = new TextDecoder();
    let at = 8;
    for (let i = 0; i < count; i++) {
        const names = view.getUint32(at, true);
        const size = view.getUint32(at + 4, true);
        at += 8;
        const name = decoder.decode(bytes.subarray(at, at + names));
        at += names;
        if (at + size > bytes.length) throw new Error("Truncated artifact packet");
        files.set(name, bytes.subarray(at, at + size));
        at += size;
    }
    if (at !== bytes.length) throw new Error("Trailing artifact packet bytes");
    return files;
}
