import fs from "node:fs";
import path from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";
import { instantiateCore } from "@bgforge/binary/core";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { dispatch, type Request, type Response } from "../src/protocol";
import { configureCore, sessionStore, type EditorSession } from "../src/session";

const ROOT = path.resolve(import.meta.dirname, "../..");
const MODULE = path.join(ROOT, "binary/wasm/formats-ie.wasm");
const fixture = new Uint8Array(fs.readFileSync(path.join(ROOT, "binary/test/fixtures/spl/two-abilities.spl")));
const opened: string[] = [];

function call<T extends Response["type"]>(request: Request, type: T): Extract<Response, { type: T }> {
    const result = dispatch(request);
    if (result.type !== type) throw new Error(JSON.stringify(result));
    return result as Extract<Response, { type: T }>;
}

function open(bytes: Uint8Array) {
    const { result } = call({ type: "open", uri: "file:///fixture.spl", bytes }, "opened");
    if (result.sessionId) opened.push(result.sessionId);
    const session = sessionStore.get(result.sessionId);
    if (!session) throw new Error(result.errors.join("; "));
    return { result, session };
}

function node(session: EditorSession, ...names: string[]) {
    const found = session.model.nodes.find((n) => n.namePath.join("/") === names.join("/"));
    if (!found) throw new Error(`missing ${names.join("/")}`);
    return found.id;
}

describe.skipIf(!builtArtifactsPresent([MODULE], "pnpm core:build"))("SPL through the core", () => {
    beforeAll(async () => configureCore(await instantiateCore(fs.readFileSync(MODULE))));
    afterEach(() => {
        for (const sessionId of opened.splice(0)) dispatch({ type: "close", sessionId });
    });
    afterAll(() => configureCore(undefined));

    test("edits only the level bytes, with undo and redo", () => {
        const { session } = open(fixture);
        expect(session.core).toBeDefined();
        call(
            { type: "editField", sessionId: session.id, nodeId: node(session, "SPL Header", "Level"), value: 7 },
            "edited",
        );
        const expected = new Uint8Array(fixture);
        expected[0x34] = 7;
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(expected);
        dispatch({ type: "undo", sessionId: session.id });
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(fixture);
        dispatch({ type: "redo", sessionId: session.id });
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(expected);
    });

    test("adds an empty ability and an effect", () => {
        const { session } = open(fixture);
        call(
            { type: "structureOp", sessionId: session.id, op: { op: "add", sectionId: node(session, "Abilities") } },
            "structure",
        );
        expect(session.core?.doc.get(1, 2, "featureBlocksCount")).toEqual({ kind: "int", value: 0 });
        call(
            { type: "structureOp", sessionId: session.id, op: { op: "add", sectionId: node(session, "Effects") } },
            "structure",
        );
        const bytes = call({ type: "serialize", sessionId: session.id }, "serialized").bytes;
        const reopened = open(bytes).session;
        expect(reopened.core?.doc.layout().sections.map((s) => (s.state === "readable" ? s.count : -1))).toEqual([
            1, 3, 5,
        ]);
    });

    test("keeps a bad count's finding and saves a readable edit", () => {
        const bytes = new Uint8Array(fixture);
        new DataView(bytes.buffer).setUint16(0x70, 0xffff, true);
        const { result, session } = open(bytes);
        expect(result.errors).toContain("effects 0..65535 past the 4 effects of the file");
        call(
            { type: "editField", sessionId: session.id, nodeId: node(session, "SPL Header", "Level"), value: 7 },
            "edited",
        );
        bytes[0x34] = 7;
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(bytes);
    });

    test("locks truncated effects and refuses save without changing bytes", () => {
        const bytes = fixture.slice(0, 0x72 + 2 * 0x28 + 24);
        const { result, session } = open(bytes);
        expect(result.errors).toContain(
            "24 bytes from the effects offset 0xc2 to the end of the file are not a multiple of 0x30",
        );
        expect(result.rootWindow.find((row) => row.name === "Effects")).toMatchObject({ editingLocked: true });
        expect(dispatch({ type: "serialize", sessionId: session.id }).type).toBe("error");
        expect(session.core?.doc.bytes()).toEqual(bytes);
    });
});
