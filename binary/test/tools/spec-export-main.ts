// Writes the spec exports the Rust core builds from, and the typed ITM API generated from the ITM export. Run with
// `pnpm spec-export` after a spec change.
import fs from "node:fs";
import path from "node:path";
import { ITEM_API_PATH, renderItemApi } from "./item-api";
import {
    CRE_EXPORT_PATH,
    ITM_EXPORT_PATH,
    RESOURCE_TYPES_EXPORT_PATH,
    creExport,
    itmExport,
    renderExport,
    resourceTypesExport,
} from "./spec-export";

const itmText = renderExport(itmExport());
const topologyText = fs.readFileSync(path.join(path.dirname(ITM_EXPORT_PATH), "itm.topology.json"), "utf8");
for (const [file, text] of [
    [ITM_EXPORT_PATH, itmText],
    [CRE_EXPORT_PATH, renderExport(creExport())],
    [RESOURCE_TYPES_EXPORT_PATH, renderExport(resourceTypesExport())],
    [ITEM_API_PATH, renderItemApi(itmText, topologyText)],
] as const) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
    console.log(file);
}
