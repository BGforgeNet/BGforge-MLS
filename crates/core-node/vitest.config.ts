import path from "node:path";
import { defineConfig } from "vitest/config";

// The addon must be built first (`pnpm core-node:build`); scripts/core-gate.sh does that before running this project.
export default defineConfig({
    test: {
        name: "core-node",
        include: [path.resolve(import.meta.dirname, "test/**/*.test.ts")],
    },
});
