import { build } from "esbuild";
import { createServer } from "node:http";
import { readFile, mkdir, writeFile, glob } from "node:fs/promises";
import path from "node:path";
import { createRequire } from "node:module";
import { once } from "node:events";
import { chromium } from "playwright";

const requestedOutput = process.argv[2];
if (!requestedOutput || !path.isAbsolute(requestedOutput))
    throw new Error("Pass an absolute output directory under tmp");
const output = path.resolve(requestedOutput);
const root = path.resolve(import.meta.dirname, "../../../..");
if (!output.startsWith(path.join(root, "tmp") + path.sep)) throw new Error("Output directory must be under tmp");
await mkdir(output, { recursive: true });
const require = createRequire(import.meta.url);
const libraryRoot = path.dirname(require.resolve("typescript"));
const libraries: Record<string, string> = {};
async function loadLibrary(name: string): Promise<void> {
    const id = `/lib.${name}.d.ts`;
    if (id in libraries) return;
    const text = await readFile(path.join(libraryRoot, id.slice(1)), "utf8");
    libraries[id] = text;
    await Promise.all([...text.matchAll(/<reference lib="([^"]+)"/g)].map((match) => loadLibrary(match[1]!)));
}
await loadLibrary("es2020");
const oracle: { dependencies: { file: string; source: string }[] } = JSON.parse(
    await readFile(path.join(root, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
);
// Repository fixtures are the same supplemental snapshots used by the native/wasm comparisons.
for await (const file of glob("transpilers/test/fixtures/**/*.{ts,td,tbaf}", { cwd: root })) {
    const id = `/fixture/${file}`;
    if (!oracle.dependencies.some((dependency) => dependency.file === id)) {
        oracle.dependencies.push({ file: id, source: await readFile(path.join(root, file), "utf8") });
    }
}
const bundle = await build({
    absWorkingDir: root,
    entryPoints: ["client/test/transform/harness/main.ts"],
    bundle: true,
    platform: "browser",
    format: "esm",
    write: false,
    define: { TS_LIBRARIES: JSON.stringify(libraries) },
    // TypeScript's optional Node host is unreachable in Chromium. Leave these imports unresolved there.
    external: ["fs", "path", "os", "crypto", "perf_hooks", "inspector", "source-map-support"],
    tsconfig: "client/tsconfig.json",
});
const worker = await build({
    absWorkingDir: root,
    entryPoints: ["client/src/transform/worker.ts"],
    bundle: true,
    platform: "browser",
    format: "esm",
    write: false,
    metafile: true,
});
if (Object.values(worker.metafile.outputs).some((item) => item.imports.length > 0)) {
    throw new Error("Worker must have no external imports");
}
const html = `<!doctype html><meta charset="utf-8"><title>Browser TD and TBAF</title>
<style>body { font: 16px system-ui; margin: 24px; background: #202124; color: #eee; }
textarea { width: 95%; height: 130px; background: #303134; color: #eee; } button { margin: 12px; padding: 8px; }
pre { white-space: pre-wrap; } output { font-weight: bold; }</style>
<h1>Browser TD and TBAF</h1><p>Read-only virtual workspace. No game installation or WeiDU.</p>
<textarea id="source" aria-label="TD source"></textarea><br>
<button id="compile">Compile and check</button><button id="save">Save output</button><output id="status">loading</output>
<pre id="output"></pre><script type="module" src="/main.mjs"></script>`;
const routes = new Map<string, { type: string; bytes: Uint8Array | string }>([
    ["/", { type: "text/html", bytes: html }],
    ["/main.mjs", { type: "text/javascript", bytes: bundle.outputFiles[0]!.contents }],
    ["/worker.mjs", { type: "text/javascript", bytes: worker.outputFiles[0]!.contents }],
    [
        "/plugin.mjs",
        { type: "text/javascript", bytes: await readFile(path.join(root, "plugins/td-plugin/dist/browser.mjs")) },
    ],
    ["/core.wasm", { type: "application/wasm", bytes: await readFile(path.join(root, "binary/wasm/formats-ie.wasm")) }],
    ["/oracle.json", { type: "application/json", bytes: JSON.stringify(oracle) }],
]);
const server = createServer((request, response) => {
    const route = routes.get(request.url ?? "/");
    if (!route) {
        response.writeHead(404).end();
        return;
    }
    response.setHeader("Content-Type", route.type);
    response.end(route.bytes);
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const address = server.address();
if (typeof address !== "object" || address === null) throw new Error("No browser harness port");
let browser: Awaited<ReturnType<typeof chromium.launch>> | undefined;
try {
    browser = await chromium.launch({ channel: "chromium-headless-shell", headless: true });
    const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(`http://127.0.0.1:${address.port}`);
    await page.locator("#status").filter({ hasText: "ready" }).waitFor({ timeout: 30000 });
    if ((await page.locator("#status").textContent()) === "passed") throw new Error("Checks passed before action");
    await page.locator("#compile").click();
    await page.waitForFunction(
        'document.querySelector("#status").value === "passed" || document.querySelector("#status").value === "failed"',
        undefined,
        { timeout: 120000 },
    );
    const checks = await page.locator("#output").textContent();
    await writeFile(path.join(output, "checks.txt"), checks ?? "");
    if ((await page.locator("#status").textContent()) !== "passed") throw new Error(checks ?? "Browser checks failed");
    const compiledScreenshot = path.join(output, "compiled.png");
    await page.evaluate("window.scrollTo(0, 0)");
    await page.screenshot({ path: compiledScreenshot, fullPage: true });
    console.log(compiledScreenshot);
    await page.locator("#save").click();
    await page.locator("#status").filter({ hasText: "read-only" }).waitFor();
    const readOnlyScreenshot = path.join(output, "read-only.png");
    await page.evaluate("window.scrollTo(0, 0)");
    await page.screenshot({ path: readOnlyScreenshot, fullPage: true });
    console.log(readOnlyScreenshot);
    if (errors.length > 0) throw new Error(errors.join("\n"));
    console.log(
        "PASS: browser worker, virtual imports, unsaved buffers, source edits, TD authoring, frozen corpus and read-only writes",
    );
} finally {
    await browser?.close();
    await new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()));
    });
}
