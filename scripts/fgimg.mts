/** Run the native image executable built by the Rust workspace. */
import { spawnSync } from "node:child_process";
import path from "node:path";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout.ts";

export function runImageCommand(args: readonly string[]): void {
    const executable = process.env.BGFORGE_FGIMG ?? path.resolve("target/release/fgimg");
    const result = spawnSync(executable, args, { stdio: "inherit", timeout: SPAWN_TIMEOUT_MS });
    if (result.error) {
        const missing = "code" in result.error && result.error.code === "ENOENT";
        throw new Error(
            missing
                ? "Build the native image executable with cargo build --release -p fgimg-cli"
                : "Native image command failed",
            { cause: result.error },
        );
    }
    process.exitCode = result.status ?? 1;
}
