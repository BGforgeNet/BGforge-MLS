import { describe, expect, it, vi } from "vitest";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { modelFromD, type DialogModel, type DialogState } from "@bgforge/shared/dialog-model";
import {
    addReply,
    addState,
    deleteState,
    moveReply,
    removeReply,
    renameState,
    setChoiceTarget,
} from "@bgforge/shared/dialog-edit-ops";
import { parseTDSource } from "../../../server/src/td/dialog-source";
import { computeDialogSourceEdit } from "../../../client/src/dialog-editor/dialog-source-edit";
import { td as transpile } from "../../../transpilers/src/core-node";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import type { PrepareRequest } from "../../../transpilers/test/oracle/differential";
import { coreSourceParsers, wasmTDOutputs } from "./td-source-helpers";
vi.mock("../../../server/src/logger", () => ({ conlog: vi.fn() }));

const source = `declare function finish(): void;
if (True()) {
    function start() {
        say(tra(1));
        reply(tra(2)).action(SetGlobal("done", "GLOBAL", 1)).goTo(finish);
        reply(tra(3)); exit();
    }
}
function finish() { say(tra(4)); reply(tra(5)); goTo(start); }
begin("D", [start, finish,]);
extendBottom("D", 0, () => { reply(tra(6)); goTo(start); });
`;
function state(model: DialogModel, id: string): DialogState {
    const found = model.roots.flatMap((r) => r.states).find((s) => s.id === id);
    if (!found) throw new Error(`Missing state ${id}`);
    return found;
}
const edits: readonly [string, (model: DialogModel) => void][] = [
    [
        "terminal flip",
        (m) => {
            const s = state(m, "start");
            setChoiceTarget(s, s.choices[0]!.id, { kind: "exit" });
        },
    ],
    [
        "remove option",
        (m) => {
            const s = state(m, "start");
            removeReply(s, s.choices[0]!.id);
        },
    ],
    [
        "reorder options",
        (m) => {
            const s = state(m, "start");
            moveReply(s, s.choices[1]!.id, -1);
        },
    ],
    [
        "add option and translation id",
        (m) => {
            addReply(m, state(m, "start")).text = "Another choice";
        },
    ],
    [
        "delete forward-declared state",
        (m) => {
            deleteState(m, state(m, "finish"));
        },
    ],
    [
        "delete gated entry state",
        (m) => {
            deleteState(m, state(m, "start"));
        },
    ],
    [
        "rename and rewrite references",
        (m) => {
            renameState(m, state(m, "start"), "opening");
        },
    ],
    [
        "insert state and translation ids",
        (m) => {
            const root = m.roots.find((r) => r.kind === "dialog");
            if (!root) throw new Error("Missing dialog root");
            const s = addState(m, root, "extra");
            s.text = "Extra line";
            addReply(m, s).text = "Goodbye";
            const start = state(m, "start");
            setChoiceTarget(start, start.choices[0]!.id, { kind: "state", stateId: s.id });
        },
    ],
];
interface Success {
    status: "success";
    artifacts: { bytes: number[] }[];
}
function requests(sources: readonly string[]): PrepareRequest[] {
    return sources.map((text) => ({
        entry: { id: "/dialog/main.td", revision: "buffer", text },
        modules: [],
        resolutions: [],
        translation: { policy: "source" },
    }));
}
function nativeD(sources: readonly string[]): string[] {
    const child = spawnSync(path.join(REPO_ROOT, "target/debug/examples/td"), {
        input: JSON.stringify(requests(sources)),
        encoding: "utf8",
        timeout: SPAWN_TIMEOUT_MS,
    });
    if (child.error) throw child.error;
    expect(child.status, child.stderr).toBe(0);
    return (JSON.parse(child.stdout) as Success[]).map((result) => {
        expect(result.status, JSON.stringify(result)).toBe("success");
        return Buffer.from(result.artifacts[0]!.bytes).toString("utf8");
    });
}
describe.each(coreSourceParsers)("%s source edit and D byte parity", (_name, parser) => {
    it.each(edits)("applies %s", async (_label, edit) => {
        const models = [parseTDSource, parser].map((parse) => {
            const model: DialogModel = {
                ...modelFromD(parse(source)),
                sourceLang: "td",
                editable: true,
                messages: Object.fromEntries(Array.from({ length: 6 }, (_, i) => [String(i + 1), `Line ${i + 1}`])),
            };
            return model;
        });
        const results = models.map((original) => {
            const edited = structuredClone(original);
            edit(edited);
            return computeDialogSourceEdit(source, edited, original);
        });
        expect(results[1]).toEqual(results[0]);
        const texts = results.map((r) => {
            expect(r.newText).not.toBeNull();
            return r.newText!;
        });
        expect(Buffer.from(texts[1]!)).toEqual(Buffer.from(texts[0]!));
        const d = await Promise.all(
            texts.map(async (text) => {
                const result = await transpile("/dialog/main.td", text);
                return result.output;
            }),
        );
        expect(Buffer.from(d[1]!)).toEqual(Buffer.from(d[0]!));
        expect(nativeD(texts)).toEqual(d);
        expect(wasmTDOutputs(requests(texts))).toEqual(d);
        expect(parser(texts[1]!)).toEqual(parseTDSource(texts[0]!));
    });
});
