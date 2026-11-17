import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { afterEach, beforeEach, expect, it } from "vitest";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout.ts";

const ROOT = path.resolve(__dirname, "../../..");
let directory: string;
let fixture: string;
let repository: string;

function git(args: string[]): void {
    const result = spawnSync("git", args, { encoding: "utf8", timeout: SPAWN_TIMEOUT_MS });
    if (result.status !== 0) throw new Error(result.stderr);
}

function run() {
    return spawnSync(
        "bash",
        [
            "-c",
            'source "$1"; verify_external_repos "$2"',
            "--",
            path.join(fixture, "scripts/external-repos-lib.sh"),
            path.join(fixture, "external"),
        ],
        {
            env: { ...process.env, BGFORGE_EXTERNAL_READONLY: "1" },
            encoding: "utf8",
            timeout: SPAWN_TIMEOUT_MS,
        },
    );
}

beforeEach(() => {
    fs.mkdirSync(path.join(ROOT, "tmp"), { recursive: true });
    directory = fs.mkdtempSync(path.join(ROOT, "tmp/external-boundary-"));
    fixture = path.join(directory, "worktree");
    repository = path.join(directory, "shared/corpus");
    fs.mkdirSync(path.join(fixture, "scripts"), { recursive: true });
    fs.mkdirSync(path.join(fixture, "external"), { recursive: true });
    fs.mkdirSync(repository, { recursive: true });
    fs.copyFileSync(
        path.join(ROOT, "scripts/external-repos-lib.sh"),
        path.join(fixture, "scripts/external-repos-lib.sh"),
    );
    fs.symlinkSync(path.join(directory, "shared"), path.join(fixture, "external/fallout"));
    git(["init", "-q", "--initial-branch=fixture", repository]);
    fs.writeFileSync(path.join(repository, "data"), "original\n");
    git(["-C", repository, "add", "data"]);
    git([
        "-C",
        repository,
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "-qm",
        "Fixture",
    ]);
});

afterEach(() => fs.rmSync(directory, { recursive: true, force: true }));

it("refuses a missing shared corpus", () => {
    fs.unlinkSync(path.join(fixture, "external/fallout"));
    const result = run();
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("No external repositories are available");
});

it("accepts clean shared fixtures without mutation helpers", () => {
    const result = run();
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("External repositories verified read-only");
});

it("reports tracked changes without discarding them", () => {
    fs.writeFileSync(path.join(repository, "data"), "changed\n");
    const result = run();
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("External fixture has tracked changes");
    expect(fs.readFileSync(path.join(repository, "data"), "utf8")).toBe("changed\n");
});
