import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { parse } from "yaml";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout.ts";

const root = path.resolve(import.meta.dirname, "../../..");
const script = path.join(root, "actions/_shared/run-cli.sh");

function runCli(cli: string, check: boolean, typecheck?: string): string[] {
    const scratch = path.join(root, "tmp");
    fs.mkdirSync(scratch, { recursive: true });
    const dir = fs.mkdtempSync(path.join(scratch, "action-run-cli-"));
    try {
        const list = path.join(dir, "inputs");
        fs.writeFileSync(list, "dialog sample.td\n");
        fs.writeFileSync(path.join(dir, cli), '#!/bin/bash\nprintf "%s\\0" "$@"\n', { mode: 0o755 });

        const proc = spawnSync(script, [], {
            env: {
                ...process.env,
                PATH: dir + path.delimiter + process.env.PATH,
                CLI: cli,
                COUNT: "1",
                LIST: list,
                CHECK_MODE: String(check),
                TYPECHECK: typecheck,
            },
            encoding: "utf8",
            timeout: SPAWN_TIMEOUT_MS,
        });
        expect(proc.status, proc.stderr).toBe(0);
        return proc.stdout.split("\0").slice(0, -1);
    } finally {
        fs.rmSync(dir, { recursive: true, force: true });
    }
}

describe("transpile Action typecheck input", () => {
    it("defaults to true and passes the input to the shared runner", () => {
        const action = parse(fs.readFileSync(path.join(root, "actions/transpile/action.yml"), "utf8")) as {
            inputs: Record<string, { default: string }>;
            runs: { steps: { env?: Record<string, string> }[] };
        };
        expect(action.inputs.typecheck?.default).toBe("true");
        expect(action.runs.steps.find(({ env }) => env?.CLI === "fgtp")?.env?.TYPECHECK).toBe(
            "${{ inputs.typecheck }}",
        );
    });

    it("leaves the default command line compatible with older fgtp versions", () => {
        expect(runCli("fgtp", false, "true")).toEqual(["dialog sample.td", "--save"]);
    });

    it("passes the opt-out in both save and check modes", () => {
        expect(runCli("fgtp", false, "false")).toEqual(["dialog sample.td", "--save", "--no-typecheck"]);
        expect(runCli("fgtp", true, "false")).toEqual(["dialog sample.td", "--check", "--no-typecheck"]);
    });

    it("keeps the existing arguments for the other Actions sharing the runner", () => {
        expect(runCli("fgbin", false)).toEqual(["dialog sample.td", "--save"]);
        expect(runCli("fgfmt", true, "false")).toEqual(["dialog sample.td", "--check"]);
    });
});
