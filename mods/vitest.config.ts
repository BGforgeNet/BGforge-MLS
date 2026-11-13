import path from "node:path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    resolve: {
        alias: { "@bgforge/binary/core": path.resolve(import.meta.dirname, "../binary/src/core/index.ts") },
    },
    test: {
        name: "mods",
        include: [path.resolve(import.meta.dirname, "test/**/*.test.ts")],
    },
});
