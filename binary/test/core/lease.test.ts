import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { createCore, instantiateCore, type Core, type CoreExports } from "@bgforge/binary/core";

const root = path.resolve(import.meta.dirname, "../../..");
const moduleFile = path.join(root, "binary/wasm/formats-ie.wasm");
const vector = new Uint8Array(
    Buffer.from(
        fs
            .readFileSync(path.join(root, "crates/image-fallout/tests/fixtures/aliased-tail.frm.hex"), "utf8")
            .replaceAll(/\s/g, ""),
        "hex",
    ),
);
let core: Core;
beforeAll(async () => {
    core = await instantiateCore(fs.readFileSync(moduleFile));
});

function open(): number {
    const result = core.imageOpen(vector, "frm");
    if (!result.ok) throw new Error("Expected valid FRM");
    return result.value.handle;
}

describe.skipIf(!builtArtifactsPresent([moduleFile], "pnpm core:build"))("wasm byte leases", () => {
    test("invalidates leases when linear memory grows outside the shim", async () => {
        // This package omits browser types; Node supplies the standard wasm instantiate API at runtime.
        const api = (
            globalThis as unknown as {
                WebAssembly: {
                    instantiate(bytes: Uint8Array, imports: object): Promise<{ instance: { exports: object } }>;
                };
            }
        ).WebAssembly;
        const { instance } = await api.instantiate(fs.readFileSync(moduleFile), {});
        // The built module exports the boundary table and a normal, unshared wasm memory.
        const exports = instance.exports as CoreExports & { memory: { grow(pages: number): number } };
        const isolated = createCore(exports);
        const opened = isolated.imageOpen(vector, "frm");
        if (!opened.ok) throw new Error("Expected valid FRM");
        try {
            const lease = isolated.imageFramesLease(opened.value.handle, [0]);
            const before = lease.bytes.buffer;
            exports.memory.grow(1);
            expect(exports.memory.buffer).not.toBe(before);
            expect(() => lease.bytes).toThrow(/expired/i);
            const scoped = isolated.imageFramesLease(opened.value.handle, [0]);
            expect(() => scoped.read(() => exports.memory.grow(1))).toThrow(/expired/i);
            expect(() => isolated.withImageFrames(opened.value.handle, [0], () => exports.memory.grow(1))).toThrow(
                /expired/i,
            );
            expect(() =>
                isolated.imageOpen(
                    {
                        byteLength: vector.length,
                        readInto(target) {
                            target.set(vector);
                            exports.memory.grow(1);
                        },
                    },
                    "frm",
                ),
            ).toThrow(/memory.*(changed|grew)/i);
        } finally {
            isolated.imageFree(opened.value.handle);
        }
    });
    test("reads a file straight into the allocation consumed by the document", () => {
        const file = path.join(root, "crates/formats-ie/tests/fixtures/two-abilities.itm");
        const expected = fs.readFileSync(file);
        let target: Uint8Array | undefined;
        const result = core.imageOpen(
            {
                byteLength: vector.length,
                readInto(bytes) {
                    target = bytes;
                    bytes.set(vector);
                    expect(() => core.info()).toThrow(/input|read/i);
                },
            },
            "frm",
        );
        expect(result.ok).toBe(true);
        expect(target?.byteOffset).toBeGreaterThan(0);
        if (!result.ok) return;
        try {
            expect(core.imageFrames(result.value.handle, [0]).length).toBeGreaterThan(32);
            // The same source contract accepts a disk read without an intermediate byte buffer.
            const fd = fs.openSync(file, "r");
            try {
                const refused = core.imageOpen(
                    {
                        byteLength: expected.length,
                        readInto(bytes) {
                            let offset = 0;
                            while (offset < bytes.length) {
                                const count = fs.readSync(fd, bytes, offset, bytes.length - offset, offset);
                                if (count === 0) throw new Error("Unexpected end of file");
                                offset += count;
                            }
                            expect(bytes).toEqual(new Uint8Array(expected));
                        },
                    },
                    "frm",
                );
                expect(refused.ok).toBe(false);
            } finally {
                fs.closeSync(fd);
            }
        } finally {
            core.imageFree(result.value.handle);
        }
    });

    test("invalidates a borrowed frame packet before the next call", () => {
        const handle = open();
        try {
            const lease = core.imageFramesLease(handle, [0]);
            expect(lease.bytes.byteOffset).toBeGreaterThan(0);
            const owned = lease.copy();
            expect(owned.buffer).not.toBe(lease.bytes.buffer);
            expect(owned).toEqual(lease.bytes);
            core.info();
            expect(() => lease.bytes).toThrow(/expired/i);
            expect(() => lease.copy()).toThrow(/expired/i);
            expect(new DataView(owned.buffer).getUint32(8, true)).toBe(1);
        } finally {
            core.imageFree(handle);
        }
    });

    test("retains the latest frame batch in the core without exposing owned edits", () => {
        const handle = open();
        try {
            const first = core.imageFramesLease(handle, [0]);
            const address = first.bytes.byteOffset;
            const expected = first.copy();
            const owned = core.imageFrames(handle, [0]);
            owned.fill(0);
            core.info();
            const next = core.imageFramesLease(handle, [0]);
            expect(next.bytes.byteOffset).toBe(address);
            expect(next.bytes).toEqual(expected);
            expect(() => first.bytes).toThrow(/expired/i);
        } finally {
            core.imageFree(handle);
        }
    });

    test("rejects asynchronous sources before host inflate can open the document", () => {
        expect(() =>
            core.imageOpen(
                {
                    byteLength: vector.length,
                    readInto(target) {
                        target.set(vector);
                        return Promise.resolve();
                    },
                },
                "bam",
                () => undefined,
            ),
        ).toThrow(/synchronous/i);
        expect(core.info().formats.length).toBeGreaterThan(0);
    });

    test("rejects asynchronous host inflate callbacks", () => {
        // Reflect exercises JavaScript callers that do not have the synchronous TypeScript signature.
        expect(() => Reflect.apply(core.imageOpen, core, [vector, "bam", () => Promise.resolve(vector)])).toThrow(
            /synchronous/i,
        );
        expect(core.info().formats.length).toBeGreaterThan(0);
    });

    test("guards scoped reads and leaves the core usable after a reader throws", () => {
        const handle = open();
        try {
            const length = core.withImageFrames(handle, [0], (packet) => {
                expect(() => core.imageFree(handle)).toThrow(/read|lease/i);
                return new DataView(packet.buffer, packet.byteOffset, packet.byteLength).getUint32(8, true);
            });
            expect(length).toBe(1);
            expect(() =>
                core.withImageFrames(handle, [0], () => {
                    throw new Error("stop reading");
                }),
            ).toThrow("stop reading");
            expect(() => core.withImageFrames(handle, [0], () => Promise.resolve(1))).toThrow(/synchronous/i);
            expect(core.imageFrames(handle, [0]).length).toBeGreaterThan(32);
        } finally {
            core.imageFree(handle);
        }
    });

    test("cleans up input allocations when filling fails", () => {
        expect(() =>
            core.imageOpen(
                {
                    byteLength: 1024,
                    readInto() {
                        throw new Error("read failed");
                    },
                },
                "frm",
            ),
        ).toThrow("read failed");
        const handle = open();
        core.imageFree(handle);
    });
});
