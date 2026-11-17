/**
 * Vitest globalSetup for the binary suite.
 *
 * Live dev:web / code-server sessions open real fixtures under external/ and
 * can leave them mutated (edited bytes, or a saved .json snapshot alongside a
 * .pro/.map). A dirty fixture then fails a later round-trip test with a
 * confusing byte-mismatch assertion instead of a clear "fixtures need a
 * reset" signal. Detect drift once per run and reset it automatically,
 * mirroring what scripts/reset-external.sh already does for the whole repo.
 * Read-only fixture runs verify tracked files and submodules directly and never invoke that reset entry.
 */

import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";

const REPO_ROOT = path.resolve(__dirname, "..", "..");
const EXTERNAL_ROOTS = [path.join(REPO_ROOT, "external/fallout"), path.join(REPO_ROOT, "external/infinity-engine")];

/** Mirrors reset-external.sh's own `[[ -d "$dir/.git" ]]` checkout test. */
function isGitCheckout(dir: string): boolean {
    const gitPath = path.join(dir, ".git");
    return fs.existsSync(gitPath) && fs.statSync(gitPath).isDirectory();
}

function isDirty(checkoutDir: string): boolean {
    const status = execFileSync("git", ["-C", checkoutDir, "status", "--porcelain"], {
        encoding: "utf-8",
        timeout: SPAWN_TIMEOUT_MS,
    });
    return status.trim().length > 0;
}

export default function setup(): void {
    const roots = EXTERNAL_ROOTS.filter((root) => fs.existsSync(root));
    if (roots.length === 0) return; // external/ not fetched at all - tests already skip/fail loudly

    const checkoutDirs = roots.flatMap((root) =>
        fs
            .readdirSync(root, { withFileTypes: true })
            .filter((entry) => entry.isDirectory())
            .map((entry) => path.join(root, entry.name))
            .filter((dir) => isGitCheckout(dir)),
    );

    if (process.env.BGFORGE_EXTERNAL_READONLY === "1") {
        for (const dir of checkoutDirs) {
            execFileSync(
                "git",
                ["--no-optional-locks", "-C", dir, "diff", "--no-ext-diff", "--no-textconv", "--quiet", "HEAD", "--"],
                { stdio: "inherit", timeout: SPAWN_TIMEOUT_MS },
            );
            execFileSync(
                "git",
                [
                    "--no-optional-locks",
                    "-C",
                    dir,
                    "submodule",
                    "foreach",
                    "--recursive",
                    "--quiet",
                    "git --no-optional-locks diff --no-ext-diff --no-textconv --quiet HEAD --",
                ],
                { stdio: "inherit", timeout: SPAWN_TIMEOUT_MS },
            );
        }
        return;
    }

    const dirty = checkoutDirs.some((dir) => isDirty(dir));
    if (!dirty) return;

    console.log("[binary] external/ fixtures have drifted from HEAD - resetting via scripts/reset-external.sh");
    // Its own bound rather than the shared one: this script clones any missing external repo, so on a cold
    // checkout it is doing network work measured in minutes, not the seconds every other spawn here takes.
    execFileSync(path.join(REPO_ROOT, "scripts", "reset-external.sh"), [], {
        stdio: "inherit",
        timeout: 15 * 60 * 1000,
    });
}
