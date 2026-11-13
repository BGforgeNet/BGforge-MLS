import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { defaultCore } from "../../src/core/runtime";
import { parseTlk as oracle } from "../oracles/tlk";
import { parseTlk } from "../../src/archive/tlk-core";

function table(texts: Uint8Array[]): Uint8Array {
    const strings = 18 + 26 * texts.length;
    const bytes = new Uint8Array(strings + texts.reduce((n, b) => n + b.length, 0));
    bytes.set(new TextEncoder().encode("TLK V1  "));
    const view = new DataView(bytes.buffer);
    view.setUint32(10, texts.length, true);
    view.setUint32(14, strings, true);
    let offset = 0;
    for (const [i, text] of texts.entries()) {
        view.setUint16(18 + i * 26, 1, true);
        view.setUint32(36 + i * 26, offset, true);
        view.setUint32(40 + i * 26, text.length, true);
        bytes.set(text, strings + offset);
        offset += text.length;
    }
    return bytes;
}

describe("TLK core", () => {
    it("pins the compiled specification and preserves raw bytes", () => {
        const core = defaultCore();
        expect(core.info().tlkSpec).toBe(
            fs.readFileSync(path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/tlk.json"), "utf8"),
        );
        const bytes = table([new TextEncoder().encode("Hello\0ignored"), new Uint8Array()]);
        const opened = core.openTlk(bytes);
        expect(opened.ok).toBe(true);
        if (!opened.ok) return;
        const doc = opened.value;
        try {
            expect(doc.count).toBe(2);
            expect(doc.get(0).bytes).toEqual([...new TextEncoder().encode("Hello\0ignored")]);
            expect(doc.get(0).flags).toBe(1);
            expect(doc.get(1).bytes).toEqual([]);
            expect(doc.get(2).bytes).toBeNull();
            expect(doc.rows(0, 2).map((row) => row.bytes && [...row.bytes])).toEqual([
                [...new TextEncoder().encode("Hello\0ignored")],
                [],
            ]);
            expect(doc.validate()).toEqual([]);
            expect(doc.bytes()).toEqual(bytes);
            expect(doc.encode()).toEqual({ ok: true, value: bytes });
            expect(doc.entry(0)?.length).toBe(13);
        } finally {
            doc.free();
        }
        expect(() => doc.get(0)).toThrow(/handle/);
    });

    it("matches independent decoding for supported labels, BOMs and malformed bytes", () => {
        const samples = [
            [0x81, 0x8d, 0x8f, 0x90, 0x9d],
            [0xc0, 0x42],
            [0xef, 0xbb, 0xbf, 65],
            [0xff, 0xfe, 65, 0],
            [0xfe, 0xff, 0, 65],
            [0xe1, 0x80, 0x41],
            [0x82, 0xa0],
            [0x1b, 0x24, 0x42, 0x24, 0x22],
            [0xf0, 0x9f, 0x98, 0x80],
        ].map((b) => Uint8Array.from(b));
        const bytes = table(samples);
        for (const encoding of [
            undefined,
            "utf-8",
            "windows-1250",
            "windows-1251",
            "windows-1252",
            "windows-1254",
            "shift_jis",
            "gbk",
            "euc-kr",
            "big5",
            "utf-16le",
            "utf-16be",
            "iso-2022-jp",
            "latin1",
            "ascii",
        ]) {
            const old = oracle(bytes, { encoding });
            const current = parseTlk(bytes, { encoding });
            try {
                for (let i = 0; i < samples.length; i++) expect(current.get(i), `${encoding}/${i}`).toBe(old.get(i));
            } finally {
                old.close();
                current.close();
            }
        }
    });

    it("opens malformed extents with diagnostics and keeps other strings usable", () => {
        const bytes = table([new TextEncoder().encode("one"), new TextEncoder().encode("two")]);
        new DataView(bytes.buffer).setUint32(40, 10000, true);
        const opened = defaultCore().openTlk(bytes);
        expect(opened.ok).toBe(true);
        if (!opened.ok) return;
        try {
            expect(opened.value.openDiagnostics.length).toBeGreaterThan(0);
            expect(opened.value.validate().length).toBeGreaterThan(0);
            expect(opened.value.get(0).diagnostics.length).toBeGreaterThan(0);
            expect(opened.value.get(1).bytes).toEqual([116, 119, 111]);
            expect(opened.value.encode().ok).toBe(false);
        } finally {
            opened.value.free();
        }
    });

    it("keeps raw no-text bytes and reports overflowing extents without refusing the table", async () => {
        const bytes = table([new TextEncoder().encode("ABC")]);
        const view = new DataView(bytes.buffer);
        view.setUint16(18, 0, true);
        const opened = defaultCore().openTlk(bytes);
        expect(opened.ok).toBe(true);
        if (!opened.ok) return;
        try {
            expect(opened.value.get(0)).toEqual({ bytes: [65, 66, 67], flags: 0, diagnostics: [] });
            expect(opened.value.rows(0, 1)[0]?.bytes).toEqual(Uint8Array.from([65, 66, 67]));
        } finally {
            opened.value.free();
        }
        view.setUint32(14, 0xfffffff0, true);
        view.setUint32(36, 0x20, true);
        view.setUint16(18, 1, true);
        const overflow = defaultCore().openTlk(bytes);
        expect(overflow.ok).toBe(true);
        if (!overflow.ok) return;
        try {
            expect(overflow.value.get(0).bytes).toBeNull();
            expect(overflow.value.get(0).diagnostics.length).toBeGreaterThan(0);
            expect(overflow.value.range(0).diagnostics.length).toBeGreaterThan(0);
        } finally {
            overflow.value.free();
        }
        view.setUint16(18, 0, true);
        const current = parseTlk(bytes);
        try {
            expect(await current.search("a")).toEqual([]);
            expect(current.get(0)).toBe("");
            expect(current.validate().length).toBeGreaterThan(0);
        } finally {
            current.close();
        }
    });

    it("searches with JS contextual lowercasing and keeps raw matches in order", async () => {
        const texts = ["SWORD", "swordfish", "", "\u039F\u03A3", "\u03BF\u03C2", "\u0130", "\uD83D\uDE00"];
        const bytes = table(texts.map((text) => new TextEncoder().encode(text)));
        const old = oracle(bytes);
        const current = parseTlk(bytes);
        try {
            /* eslint-disable no-await-in-loop -- Searches initialize shared mutable table caches. */
            for (const query of ["", "sword", "\u03BF\u03C2", "i", "\uD83D\uDE00", "\uD800"]) {
                for (const limit of [0, 1, 1.5, 100, -1, NaN, Infinity]) {
                    expect(await current.search(query, { limit }), `${query}/${limit}`).toEqual(
                        await old.search(query, { limit }),
                    );
                }
            }
            /* eslint-enable no-await-in-loop */
        } finally {
            old.close();
            current.close();
        }
    });

    it("keeps handle metadata current after append and refuses a different replacement header", () => {
        const bytes = table([Uint8Array.from([65])]);
        const opened = defaultCore().openTlk(bytes);
        expect(opened.ok).toBe(true);
        if (!opened.ok) return;
        try {
            expect(opened.value.append(Uint8Array.from([66]))).toBe(1);
            expect(opened.value.count).toBe(2);
            expect(opened.value.append(Uint8Array.from([66]))).toBe(1);
            expect(opened.value.count).toBe(2);
            expect(opened.value.get(1).bytes).toEqual([66]);
            const before = opened.value.bytes();
            expect(() => opened.value.load(bytes)).toThrow(/retain the opened header/);
            expect(opened.value.bytes()).toEqual(before);
        } finally {
            opened.value.free();
        }
        new DataView(bytes.buffer).setUint32(40, 10000, true);
        const damaged = defaultCore().openTlk(bytes);
        expect(damaged.ok).toBe(true);
        if (!damaged.ok) return;
        try {
            expect(() => damaged.value.append(Uint8Array.from([66]))).toThrow(/exceeds file size/);
            expect(damaged.value.count).toBe(1);
            expect(damaged.value.bytes()).toEqual(bytes);
        } finally {
            damaged.value.free();
        }
    });
});
