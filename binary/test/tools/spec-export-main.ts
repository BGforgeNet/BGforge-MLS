// Writes the spec exports the Rust core builds from, and the typed API generated from them. Run with
// `pnpm spec-export` after a spec change.
import fs from "node:fs";
import path from "node:path";
import { CORE_API_PATH, renderCoreApi } from "./core-api";
import {
    ARE_EXPORT_PATH,
    CRE_EXPORT_PATH,
    EFF_EXPORT_PATH,
    ITM_EXPORT_PATH,
    SPL_EXPORT_PATH,
    RESOURCE_TYPES_EXPORT_PATH,
    STO_EXPORT_PATH,
    areExport,
    creExport,
    effExport,
    itmExport,
    splExport,
    renderExport,
    resourceTypesExport,
    stoExport,
} from "./spec-export";

const exports = {
    itm: [ITM_EXPORT_PATH, renderExport(itmExport())],
    spl: [SPL_EXPORT_PATH, renderExport(splExport())],
    eff: [EFF_EXPORT_PATH, renderExport(effExport())],
    cre: [CRE_EXPORT_PATH, renderExport(creExport())],
    are: [ARE_EXPORT_PATH, renderExport(areExport())],
    sto: [STO_EXPORT_PATH, renderExport(stoExport())],
} as const;
const source = (format: keyof typeof exports) => ({
    exportText: exports[format][1],
    topologyText: fs.readFileSync(path.join(path.dirname(exports[format][0]), `${format}.topology.json`), "utf8"),
});

for (const [file, text] of [
    ...Object.values(exports),
    [RESOURCE_TYPES_EXPORT_PATH, renderExport(resourceTypesExport())],
    [CORE_API_PATH, renderCoreApi({ itm: source("itm"), cre: source("cre"), are: source("are"), sto: source("sto") })],
] as const) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text);
    console.log(file);
}
