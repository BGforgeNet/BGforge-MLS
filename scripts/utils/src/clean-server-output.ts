/** Remove generated server bundles while preserving data and unrelated files. */
import fs from "node:fs";
import path from "node:path";

export function cleanServerOutput(root: string): void {
    const output = path.resolve(root, "server/out");
    if (!fs.existsSync(output)) return;
    for (const entry of fs.readdirSync(output, { withFileTypes: true })) {
        const file = path.join(output, entry.name);
        if (entry.isSymbolicLink()) continue;
        if (entry.isDirectory() && entry.name === "sslc-emscripten-noderawfs") {
            fs.rmSync(file, { recursive: true });
        } else if (entry.isFile() && /\.(?:[cm]?js|map|wasm|d\.ts)$/.test(entry.name)) {
            fs.unlinkSync(file);
        }
    }
}
