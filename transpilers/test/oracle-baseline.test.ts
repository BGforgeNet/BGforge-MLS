import { describe, expect, it } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { REPO_ROOT } from "./repo-root";
import { parseTDSource } from "../../server/src/td/dialog-source";
import { transpile as td } from "../td/src/index";
import { transpileWithSourceMap as tbaf } from "../tbaf/src/index";
import { differential, type PrepareRequest } from "./oracle/differential";

interface Case {
    kind: "td" | "tbaf";
    file: string;
    source: string;
    sha256: string;
    result: unknown;
    modules: { file: string; source: string }[];
}
interface Oracle {
    cases: Case[];
    models: { file: string; source: string; model: unknown }[];
    corpus: { file: string; sha256: string; group: string }[];
}
const oracle: Oracle = JSON.parse(
    fs.readFileSync(path.join(REPO_ROOT, "transpilers/test/fixtures/oracle/baseline.json"), "utf8"),
);

describe("frozen transform oracle", () => {
    it("accounts for physical paths, distinct TD contents and all repository and real mod entries", () => {
        expect(oracle.corpus).toHaveLength(33);
        expect(new Set(oracle.corpus.map((item) => item.sha256)).size).toBe(24);
        expect(oracle.corpus.filter((item) => item.group === "repository")).toHaveLength(15);
        expect(oracle.corpus.filter((item) => item.group === "external")).toHaveLength(9);
        const hashes = new Set(oracle.cases.filter((item) => item.kind === "td").map((item) => item.sha256));
        expect(oracle.corpus.filter((item) => !hashes.has(item.sha256))).toEqual([]);
        expect(
            oracle.cases.filter((item) => createHash("sha256").update(item.source).digest("hex") !== item.sha256),
        ).toEqual([]);
    });
    it("preserves source-dialog models and edit ranges", () => {
        const actual = oracle.models.map((item) => ({
            file: item.file,
            source: item.source,
            model: parseTDSource(item.source),
        }));
        expect(actual).toEqual(oracle.models);
    });
    it("calls both sides on the same immutable inputs, including inline refusals", async () => {
        // Imported graphs have separate bundler and module-boundary comparisons. Standalone wrappers need no disk.
        const cases = oracle.cases.filter((item) => item.modules.length === 0 && !/^\s*import\s/m.test(item.source));
        expect(cases.length).toBeGreaterThan(100);
        for (const item of cases) {
            const input: PrepareRequest = {
                entry: { id: item.file, revision: item.sha256, text: item.source },
                modules: [],
                resolutions: [],
                translation: { policy: "source" },
            };
            // Complete each baseline call before its shared parser project receives the next source.
            // eslint-disable-next-line no-await-in-loop
            const pair = await differential(
                input,
                async () => item.result,
                async (request) => {
                    try {
                        return {
                            status: "success",
                            ...(await (item.kind === "td" ? td : tbaf)(request.entry.id, request.entry.text)),
                        };
                    } catch (error) {
                        if (!(error instanceof Error)) throw error;
                        return {
                            status: "refused",
                            message: error.message,
                            location: "location" in error ? error.location : undefined,
                        };
                    }
                },
            );
            // Frozen JSON represents unmapped array slots as null and omits absent object fields.
            // eslint-disable-next-line unicorn/prefer-structured-clone
            expect(JSON.parse(JSON.stringify(pair.candidate)), item.file).toEqual(pair.baseline);
        }
    });
});
