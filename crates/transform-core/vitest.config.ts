import path from "node:path";
import { defineConfig } from "vitest/config";

// Native and wasm artifacts are built by scripts/core-gate.sh before this project runs.
export default defineConfig({
    resolve: {
        alias: {
            "@bgforge/transpile/internal": path.resolve(import.meta.dirname, "../../transpilers/src/internal.ts"),
            "@bgforge/binary/wasm": path.resolve(import.meta.dirname, "../../binary/src/wasm.ts"),
        },
    },
    test: {
        name: "transform-core",
        include: [path.resolve(import.meta.dirname, "test/**/*.test.ts")],
        // The frozen corpus keeps the same budget as the transpiler project that supplies its oracle.
        testTimeout: 60000,
    },
});
