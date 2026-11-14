/** Run the native image executable built by the Rust workspace. */
import { spawnSync } from "node:child_process";
import path from "node:path";

export function runImageCommand(args: readonly string[]): void {
    const executable = process.env.BGFORGE_FGIMG ?? path.resolve("target/release/fgimg");
    const result = spawnSync(executable, args, { stdio: "inherit" });
    if (result.error)
        throw new Error("Build the native image executable with cargo build --release -p fgimg-cli", {
            cause: result.error,
        });
    process.exitCode = result.status ?? 1;
}
