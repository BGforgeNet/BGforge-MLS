/**
 * Vitest configuration for the server smoke test.
 * Separated from the main config because it requires a built server bundle.
 */

import { defineConfig } from "vitest/config";
import path from "path";

export default defineConfig({
    test: {
        name: "server-smoke",
        // Absolute so discovery works both from server/ and from the repo root.
        include: [
            path.resolve(import.meta.dirname, "test/typescript-lsp.test.ts"),
            path.resolve(import.meta.dirname, "test/smoke-stdio.test.ts"),
            path.resolve(import.meta.dirname, "test/lsp-probe.test.ts"),
            path.resolve(import.meta.dirname, "test/tssl-worker-smoke.test.ts"),
            path.resolve(import.meta.dirname, "test/transpile-worker-smoke.test.ts"),
        ],
        // 60s like every suite in the parallel test.sh block: core saturation makes
        // near-threshold tests trip stochastically where cores are scarce; the timeout
        // guards against hangs, not slowness.
        testTimeout: 60000,
        // Hooks get the same budget for the same reason: vitest defaults hookTimeout to 10s
        // whatever testTimeout is, so a hook that builds or checks a fixture trips it while
        // every test in the file passes.
        hookTimeout: 60000,
    },
});
