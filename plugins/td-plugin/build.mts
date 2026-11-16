import { build } from "esbuild";
import { mkdir, copyFile } from "node:fs/promises";
import { runtimeDefines } from "./runtime-assets.mts";

await mkdir("plugins/td-plugin/dist", { recursive: true });
await build({
    entryPoints: ["plugins/td-plugin/src/browser.ts"],
    outfile: "plugins/td-plugin/dist/browser.mjs",
    bundle: true,
    platform: "browser",
    format: "esm",
    define: runtimeDefines(),
    minify: true,
});
await copyFile("plugins/td-plugin/dist/browser.mjs", process.argv[2] ?? "node_modules/bgforge-td-plugin/browser.mjs");
