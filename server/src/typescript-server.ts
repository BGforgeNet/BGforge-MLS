/** Start the TypeScript LSP with paths resolved from this package's installation. */
import { spawn } from "node:child_process";
import path from "node:path";
import { StreamMessageReader, StreamMessageWriter } from "vscode-languageserver/node";

const child = spawn(
    process.execPath,
    [require.resolve("typescript-language-server/lib/cli.mjs"), ...process.argv.slice(2)],
    {
        stdio: ["pipe", "inherit", "inherit"],
    },
);
const reader = new StreamMessageReader(process.stdin);
const writer = new StreamMessageWriter(child.stdin!);
let lastWrite = Promise.resolve();

reader.listen((message) => {
    if ("method" in message && message.method === "initialize" && "params" in message) {
        const params = message.params as { initializationOptions?: Record<string, unknown> };
        params.initializationOptions = {
            ...params.initializationOptions,
            tsserver: { path: require.resolve("typescript/lib/tsserver.js") },
            plugins: ["td-plugin", "tssl-plugin"].map((name) => ({
                name: `@bgforge/mls-server/out/${name}`,
                location: path.resolve(__dirname, "../../.."),
                languages: ["typescript"],
            })),
        };
    }
    lastWrite = writer.write(message).catch((error: unknown) => {
        console.error(error);
        child.kill();
        process.exitCode = 1;
    });
});
child.on("error", (error) => {
    console.error(error.message);
    process.exitCode = 1;
    reader.dispose();
});
child.on("exit", (code, signal) => {
    reader.dispose();
    writer.dispose();
    process.stdin.pause();
    process.exitCode ||= code ?? (signal ? 1 : 0);
});
process.stdin.on("end", () => {
    // The writer serializes messages. Drain them before forwarding EOF.
    void lastWrite.then(() => writer.end());
});
process.on("SIGTERM", () => {
    child.kill("SIGTERM");
});
process.on("SIGINT", () => {
    child.kill("SIGINT");
});
