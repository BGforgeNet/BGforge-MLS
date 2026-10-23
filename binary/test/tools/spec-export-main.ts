// Writes the ITM spec export the Rust core builds from. Run with `pnpm spec-export` after a spec change.
import fs from "node:fs";
import { ITM_EXPORT_PATH, itmExport, renderExport } from "./spec-export";

fs.writeFileSync(ITM_EXPORT_PATH, renderExport(itmExport()));
console.log(ITM_EXPORT_PATH);
