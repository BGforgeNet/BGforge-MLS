import { mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

// Repo-level tmp/ for harness screenshots, keeping the source tree clean (project convention).
// This module lives in binary-editor/test/harness/, so the repo root is three levels up.
const here = path.dirname(fileURLToPath(import.meta.url));
const configured = process.env.BINARY_EDITOR_SHOT_DIR;
const prefix = process.env.BINARY_EDITOR_SHOT_PREFIX ?? "";
if (prefix.includes("/") || prefix.includes("\\"))
    throw new Error("BINARY_EDITOR_SHOT_PREFIX must be a filename prefix");
if (configured !== undefined && !path.isAbsolute(configured))
    throw new Error("BINARY_EDITOR_SHOT_DIR must be absolute");
export const SHOT_DIR = configured ?? path.resolve(here, "../../../tmp");
mkdirSync(SHOT_DIR, { recursive: true });

/** Absolute path for a harness screenshot, under the repo tmp/ dir. */
export function shotPath(name: string): string {
    return path.join(SHOT_DIR, `${prefix}${name}`);
}
