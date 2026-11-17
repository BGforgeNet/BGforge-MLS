import path from "node:path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    resolve: {
        alias: {
            "@bgforge/binary/wasm": path.resolve(import.meta.dirname, "../binary/src/wasm.ts"),
        },
    },
    test: {
        name: "transform-transport",
        include: [path.resolve(import.meta.dirname, "test/**/*.test.ts")],
    },
});
