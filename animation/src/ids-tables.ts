/**
 * Reading an install's IDS tables.
 *
 * An IDS file maps a numeric engine constant to a short symbol, and several of them are keyed by hex id in
 * the same shape - `ANISND.IDS` and `ANIMATE.IDS` among them. One reader, so a second caller does not bring
 * a second parser with its own idea of which row wins.
 */

import { defaultCore } from "@bgforge/binary/core";

/**
 * `<hex id> <symbol> <comment>` per line, after a leading `IDS` line, latin-1.
 *
 * What the symbol MEANS is the caller's: `ANISND.IDS` gives an animation's resref prefix while
 * `ANIMATE.IDS` gives it a descriptive name, and the same id has a different symbol in each.
 */
export function readIdsCodes(bytes: Uint8Array): Map<number, string> {
    const decoded = defaultCore().textRead(bytes, { format: "ids", profile: "animation" });
    const result = new Map<number, string>();
    // The boundary's value/name arrays have the same length and already contain only the first code.
    for (let i = 0; i < decoded.values.length; i++) result.set(decoded.values[i]!, decoded.names[i]!);
    return result;
}
