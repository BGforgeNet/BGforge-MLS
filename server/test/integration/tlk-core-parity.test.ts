/** Every physical localized table, including female tables, against independent display and wire oracles. */
import fs from "node:fs";
import path from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { parseTlk } from "../../../binary/src/archive/tlk";
import { parseTlk as oracle } from "../../../binary/test/oracles/tlk";

const CORPUS = process.env.BGFORGE_TLK_CORPUS;
const REPORT = process.env.BGFORGE_TLK_PARITY_REPORT;
if (REPORT && !path.isAbsolute(REPORT)) throw new Error("BGFORGE_TLK_PARITY_REPORT must be absolute");
const files: string[] = [];
const seen = new Set<string>();
function walk(dir: string): void {
    const real = fs.realpathSync(dir);
    if (seen.has(real)) return;
    seen.add(real);
    for (const name of fs.readdirSync(dir)) {
        const file = path.join(dir, name);
        if (fs.statSync(file).isDirectory()) walk(file);
        else if (/\.tlk$/i.test(name)) files.push(file);
    }
}
if (CORPUS) for (const game of ["bg2ee", "bgee", "tob"]) walk(path.join(CORPUS, game));

describe.skipIf(!CORPUS)("TLK localized corpus", () => {
    let totalBytes = 0;
    let entries = 0;
    let views = 0;
    it.each(files.length ? files : [""])(
        "matches raw metadata and every display string: %s",
        async (file) => {
            const bytes = fs.readFileSync(file);
            totalBytes += bytes.length;
            const raw = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
            const opened = defaultCore().openTlk(bytes);
            expect(opened.ok, file).toBe(true);
            if (!opened.ok) throw new Error("A corpus table refused opening");
            const core = opened.value;
            try {
                expect(core.count).toBe(raw.getUint32(10, true));
                expect(core.languageId).toBe(raw.getUint16(8, true));
                expect(core.validate()).toEqual([]);
                const encoded = core.encode();
                expect(encoded.ok, file).toBe(true);
                if (!encoded.ok) throw new Error("A readable corpus table refused encoding");
                expect(Buffer.from(encoded.value).equals(bytes), file).toBe(true);
                for (let i = 0; i < core.count; i++) {
                    const at = 18 + i * 26;
                    const entry = core.entry(i);
                    if (
                        !entry ||
                        entry.flags !== raw.getUint16(at, true) ||
                        entry.sound.some((b, n) => b !== bytes[at + 2 + n]) ||
                        entry.volume !== raw.getUint32(at + 10, true) ||
                        entry.pitch !== raw.getUint32(at + 14, true) ||
                        entry.offset !== raw.getUint32(at + 18, true) ||
                        entry.length !== raw.getUint32(at + 22, true)
                    ) {
                        throw new Error(`${path.basename(file)} raw metadata differs at ${i}`);
                    }
                }
                entries += core.count;
            } finally {
                core.free();
            }
            // Every physical language uses its game default; the bare fallback and explicit override are distinct views.
            const gameEncoding = file.includes(`${path.sep}tob${path.sep}`) ? "windows-1252" : "utf-8";
            /* eslint-disable no-await-in-loop -- Release each table view before opening the next large view. */
            for (const encoding of [gameEncoding, undefined, "windows-1251"]) {
                const old = oracle(bytes, { encoding });
                const current = parseTlk(bytes, { encoding });
                try {
                    expect(current.count).toBe(old.count);
                    expect(current.languageId).toBe(old.languageId);
                    for (let i = 0; i < old.count; i++) {
                        if (current.get(i) !== old.get(i))
                            throw new Error(`${path.basename(file)} ${encoding} lookup differs at ${i}`);
                    }
                    for (const query of ["", "a", "the", "\u0430", "\u4E00", "\u00E9", "no-such-string-zzzz"]) {
                        expect(await current.search(query, { limit: 19 }), `${file}/${encoding}/${query}`).toEqual(
                            await old.search(query, { limit: 19 }),
                        );
                    }
                    // Names used by field metadata, tree labels, creature indexing and DLG have the same get projection.
                    for (const strref of [-1, 0xffffffff, old.count, 0, 1, 16, 46150]) {
                        expect(current.get(strref)).toBe(old.get(strref));
                    }
                    views++;
                } finally {
                    old.close();
                    current.close();
                }
            }
            /* eslint-enable no-await-in-loop */
        },
        60_000,
    );
    afterAll(() => {
        expect(files.length).toBe(40);
        expect(totalBytes).toBe(348646443);
        expect(entries).toBeGreaterThan(0);
        expect(views).toBe(120);
        if (REPORT)
            fs.appendFileSync(
                REPORT,
                JSON.stringify({ files: files.length, bytes: totalBytes, entries, views, oneSidedRefusals: 0 }) + "\n",
            );
        console.log(
            `TLK parity: files=${files.length} bytes=${totalBytes} entries=${entries} views=${views}; zero one-sided refusals`,
        );
    });
});
