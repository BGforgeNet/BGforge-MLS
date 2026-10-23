import path from "node:path";
import { defineConfig } from "vitest/config";

export default defineConfig({
    test: {
        name: "mods",
        include: [path.resolve(import.meta.dirname, "test/**/*.test.ts")],
    },
});
