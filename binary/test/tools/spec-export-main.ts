// Writes the spec exports the Rust core builds from. Run with `pnpm spec-export` after a spec change.
import fs from "node:fs";
import path from "node:path";
import {
    ITM_EXPORT_PATH,
    RESOURCE_TYPES_EXPORT_PATH,
    itmExport,
    renderExport,
    resourceTypesExport,
} from "./spec-export";

for (const [file, body] of [
    [ITM_EXPORT_PATH, itmExport()],
    [RESOURCE_TYPES_EXPORT_PATH, resourceTypesExport()],
] as const) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, renderExport(body));
    console.log(file);
}
