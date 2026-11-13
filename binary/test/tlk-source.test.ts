import { expect, it } from "vitest";
import { openTlk } from "../src/archive/tlk-core";
import { bufferSource, type ByteSource } from "../src/archive/byte-source";

function fixture(count = 1): Uint8Array {
    const bytes = new Uint8Array(18 + count * 26 + count * 3);
    bytes.set(new TextEncoder().encode("TLK V1  "));
    const view = new DataView(bytes.buffer);
    view.setUint32(10, count, true);
    view.setUint32(14, 18 + count * 26, true);
    for (let i = 0; i < count; i++) {
        view.setUint16(18 + 26 * i, 1, true);
        view.setUint32(36 + 26 * i, i * 3, true);
        view.setUint32(40 + 26 * i, 3, true);
        bytes.set([65, 66, 67], 18 + count * 26 + i * 3);
    }
    return bytes;
}

it("reads only the header, one demanded entry/text, then serves a cached lookup without reads", async () => {
    const bytes = fixture();
    const source = bufferSource(bytes);
    const reads: [number, number][] = [];
    let closes = 0;
    const table = openTlk({
        size: source.size,
        read(offset, length) {
            reads.push([offset, length]);
            return source.read(offset, length);
        },
        close() {
            closes++;
        },
    });
    try {
        expect(reads).toEqual([[0, 18]]);
        expect(table.get(0)).toBe("ABC");
        expect(reads).toEqual([
            [0, 18],
            [18, 26],
            [44, 3],
        ]);
        expect(table.get(0)).toBe("ABC");
        expect(reads.length).toBe(3);
        expect(await table.search("abc")).toEqual([{ strref: 0, text: "ABC" }]);
        expect(reads[3]).toEqual([0, 47]);
        expect(await table.search("abc")).toEqual([{ strref: 0, text: "ABC" }]);
        expect(reads.length).toBe(4);
    } finally {
        table.close();
        table.close();
    }
    expect(closes).toBe(1);
});

it("closes the owned source on a read failure during open", () => {
    let closes = 0;
    const source: ByteSource = {
        size: 47,
        read() {
            throw new Error("Read failed");
        },
        close() {
            closes++;
        },
    };
    expect(() => openTlk(source)).toThrow("Read failed");
    expect(closes).toBe(1);
});

it("shares the first search build and yields only while constructing its cache", async () => {
    const source = bufferSource(fixture(5000));
    let fullReads = 0;
    let ticks = 0;
    const interval = setInterval(() => {
        ticks++;
    }, 0);
    const table = openTlk({
        ...source,
        read(offset, length) {
            if (length === source.size) fullReads++;
            return source.read(offset, length);
        },
    });
    try {
        const [first, second] = await Promise.all([table.search("ab"), table.search("bc")]);
        expect(first).toEqual(second);
        expect(first.length).toBe(100);
        expect(fullReads).toBe(1);
        expect(ticks).toBeGreaterThanOrEqual(2);
        const before = ticks;
        expect(await table.search("ab")).toEqual(first);
        expect(ticks).toBe(before);
    } finally {
        table.close();
        clearInterval(interval);
    }
});

it("keeps malformed records open with diagnostics and closes safely during a search", async () => {
    const bytes = fixture(2);
    new DataView(bytes.buffer).setUint32(40, 10000, true);
    const table = openTlk(bufferSource(bytes));
    expect(table.get(0)).toBeUndefined();
    expect(table.get(1)).toBe("ABC");
    expect(table.validate().length).toBeGreaterThan(0);
    const searching = table.search("ab");
    table.close();
    await expect(searching).rejects.toThrow("closed");
});
