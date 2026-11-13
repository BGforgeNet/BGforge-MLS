/**
 * The size, signature and version refusals the IE parsers share, one sentence per format: what a user sees in
 * the editor when a file is not the format its extension claims.
 */

import { describe, expect, it } from "vitest";
import type { BinaryParser } from "../src/types";
import { creParser } from "../src/cre";
import { effParser } from "../src/eff";
import { itmParser } from "../src/itm";
import { splParser } from "../src/spl";
import { dlgParser } from "../src/dlg";
import { CRE_HEADER_SIZE } from "../src/cre/types";
import { EFF_TOTAL_SIZE } from "../src/eff/types";
import { ITM_HEADER_SIZE } from "../src/itm/types";
import { DLG_HEADER_SIZE } from "../src/dlg/specs/header";

/** `size` bytes opening with `prefix`, zero-filled after it. */
function file(prefix: string, size: number): Uint8Array {
    const bytes = new Uint8Array(size);
    bytes.set(new TextEncoder().encode(prefix));
    return bytes;
}

const refusal = (parser: BinaryParser, bytes: Uint8Array) => parser.parse(bytes).errors?.[0];

describe("IE parse preamble", () => {
    it.each([[dlgParser, DLG_HEADER_SIZE, "DLG V1.0", "Not a DLG file", "Unsupported DLG version", "V1.0"]] as const)(
        "%o refuses a wrong signature and a wrong version by name",
        (parser, size, good, notIt, badVersion, v) => {
            expect(refusal(parser, file(`XXXX${good.slice(4)}`, size))).toBe(`${notIt}: signature "XXXX"`);
            expect(refusal(parser, file(`${good.slice(0, 4)}V9.9`, size))).toBe(
                `${badVersion}: "V9.9" (only ${v} is supported)`,
            );
        },
    );

    it("reports ITM identity refusals from the core", () => {
        expect(refusal(itmParser, file("XXXXV1  ", ITM_HEADER_SIZE))).toBe('signature "XXXX", expected "ITM "');
        expect(refusal(itmParser, file("ITM V9.9", ITM_HEADER_SIZE))).toBe('version "V9.9", expected "V1  "');
    });

    it("reports SPL identity refusals from the core", () => {
        expect(refusal(splParser, file("XXXXV1  ", ITM_HEADER_SIZE))).toBe('signature "XXXX", expected "SPL "');
        expect(refusal(splParser, file("SPL V9.9", ITM_HEADER_SIZE))).toBe('version "V9.9", expected "V1  "');
    });

    it("reports EFF identity refusals from the core", () => {
        expect(refusal(effParser, file("XXXXV2.0", EFF_TOTAL_SIZE))).toBe('signature "XXXX", expected "EFF "');
        expect(refusal(effParser, file("EFF V9.9", EFF_TOTAL_SIZE))).toBe('version "V9.9", expected "V2.0"');
    });

    it("reports CRE identity refusals from the core", () => {
        expect(refusal(creParser, file("XXXXV1.0", CRE_HEADER_SIZE))).toBe('signature "XXXX", expected "CRE "');
        expect(refusal(creParser, file("CRE V9.9", CRE_HEADER_SIZE))).toBe('version "V9.9", expected "V1.0"');
    });

    it("refuses a file shorter than the header, naming both sizes", () => {
        expect(refusal(creParser, file("CRE V1.0", 10))).toBe(`10 bytes, the CRE header needs ${CRE_HEADER_SIZE}`);
        expect(refusal(itmParser, file("ITM V1  ", 10))).toBe(`10 bytes, the ITM header needs ${ITM_HEADER_SIZE}`);
    });
});
