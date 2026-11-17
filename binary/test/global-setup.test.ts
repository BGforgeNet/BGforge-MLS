import { afterEach, describe, expect, it, vi } from "vitest";
import { execFileSync } from "node:child_process";
import setup from "./global-setup";

vi.mock("node:child_process", () => ({ execFileSync: vi.fn() }));
vi.mock("node:fs", () => ({
    existsSync: () => true,
    statSync: () => ({ isDirectory: () => true }),
    readdirSync: () => [{ name: "fixture", isDirectory: () => true }],
}));
afterEach(() => {
    vi.clearAllMocks();
    vi.unstubAllEnvs();
});

describe("read-only fixture setup", () => {
    it("checks tracked files and submodules without invoking the reset entry", () => {
        vi.stubEnv("BGFORGE_EXTERNAL_READONLY", "1");
        setup();
        const commands = vi.mocked(execFileSync).mock.calls;
        expect(commands.map(([command]) => command)).toEqual(["git", "git", "git", "git"]);
        expect(commands.map(([, args]) => args?.slice(3))).toEqual([
            ["diff", "--no-ext-diff", "--no-textconv", "--quiet", "HEAD", "--"],
            [
                "submodule",
                "foreach",
                "--recursive",
                "--quiet",
                "git --no-optional-locks diff --no-ext-diff --no-textconv --quiet HEAD --",
            ],
            ["diff", "--no-ext-diff", "--no-textconv", "--quiet", "HEAD", "--"],
            [
                "submodule",
                "foreach",
                "--recursive",
                "--quiet",
                "git --no-optional-locks diff --no-ext-diff --no-textconv --quiet HEAD --",
            ],
        ]);
    });
    it("fails on tracked drift before any reset can run", () => {
        vi.stubEnv("BGFORGE_EXTERNAL_READONLY", "1");
        vi.mocked(execFileSync).mockImplementationOnce(() => {
            throw new Error("tracked fixture drift");
        });
        expect(setup).toThrow("tracked fixture drift");
        expect(vi.mocked(execFileSync).mock.calls.map(([command]) => command)).toEqual(["git"]);
    });
});
