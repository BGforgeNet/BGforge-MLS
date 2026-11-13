/** Installed 2DA lookups. Row position, row label and data columns remain distinct. */
import { defaultCore } from "../core";

/** One data row: its label, then cells aligned with the column names. */
export interface TwoDaRow {
    readonly name: string;
    readonly cells: readonly string[];
}

export interface TwoDaTable {
    readonly columns: readonly string[];
    readonly rows: readonly TwoDaRow[];
}

/** Related cached views share one decode and its encoding warning count. */
export function readTwoDaViews(bytes: Uint8Array): { table: TwoDaTable; names: Map<number, string>; nonAscii: number } {
    const result = defaultCore().textRead(bytes, { format: "2da", profile: "archive" });
    return {
        table: { columns: result.columns, rows: result.rows },
        names: new Map(result.rows.map((row, index) => [index, row.name])),
        nonAscii: result.source.nonAscii,
    };
}

export function parse2daRowNames(bytes: Uint8Array): Map<number, string> {
    return readTwoDaViews(bytes).names;
}

export function parse2daTable(bytes: Uint8Array): TwoDaTable {
    const result = defaultCore().textRead(bytes, { format: "2da", profile: "archive" });
    return { columns: result.columns, rows: result.rows };
}
