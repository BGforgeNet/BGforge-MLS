import { execFileSync } from "node:child_process";
import path from "node:path";
import { TsslTypechecker } from "../src/typecheck";
import { formatTypeError } from "@bgforge/transpile/internal";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";

const directory = process.argv[2];
if (!directory) throw new Error("Pass the source repository directory");
const files = execFileSync("git", ["-C", directory, "ls-files", "-z", "*.tssl"], {
    encoding: "utf8",
    timeout: SPAWN_TIMEOUT_MS,
})
    .split("\0")
    .filter(Boolean);
const checker = new TsslTypechecker();
let errors = 0;
for (const file of files) {
    const result = checker.check(path.resolve(directory, file));
    for (const error of result.errors) {
        console.error(formatTypeError(error));
        errors++;
    }
}
console.log(`TSSL types: ${files.length} files, ${errors} errors`);
if (errors) process.exitCode = 1;
