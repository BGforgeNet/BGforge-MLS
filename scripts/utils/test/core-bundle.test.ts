import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { build } from "esbuild";
import { expect, it } from "vitest";

const root = path.resolve(import.meta.dirname, "../../..");

it("loads one installed wasm file without embedding a second module in a Node bundle", async () => {
    const directory = fs.mkdtempSync(path.join(root, "tmp/core-bundle-"));
    try {
        const file = path.join(directory, "runtime.cjs");
        const module = path.join(root, "binary/wasm/formats-ie.wasm");
        fs.copyFileSync(module, path.join(directory, "formats-ie.wasm"));
        await build({
            entryPoints: [path.join(root, "binary/src/core/runtime.ts")],
            outfile: file,
            bundle: true,
            platform: "node",
            format: "cjs",
            minify: true,
            inject: [path.join(root, "binary/src/core/node-bytes.ts")],
            define: { CORE_WASM_EXTERNAL: "true", CORE_WASM_FILE: JSON.stringify("formats-ie.wasm") },
        });
        const bytes = fs.readFileSync(module);
        expect(fs.readFileSync(file, "utf8")).not.toContain(bytes.toString("base64").slice(0, 128));
        const require = createRequire(import.meta.url);
        const runtime = require(file) as { defaultCore(): { info(): { formats: { id: string }[] } } };
        expect(
            runtime
                .defaultCore()
                .info()
                .formats.map((format) => format.id),
        ).toContain("itm");
        expect(runtime.defaultCore()).toBe(runtime.defaultCore());
    } finally {
        fs.rmSync(directory, { recursive: true, force: true });
    }
});
