import fs from "node:fs";
import path from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";
import { instantiateCore } from "@bgforge/binary/core";
import { dispatch, type Request, type Response } from "../src/protocol";
import { configureCore, sessionStore } from "../src/session";

const ROOT = path.resolve(import.meta.dirname, "../..");
const fixture = new Uint8Array(fs.readFileSync(path.join(ROOT, "binary/test/fixtures/eff/values.eff")));
const opened: string[] = [];
function call<T extends Response["type"]>(request: Request, type: T): Extract<Response, { type: T }> {
    const result = dispatch(request);
    if (result.type !== type) throw new Error(`Expected ${type}, received ${result.type}`);
    return result as Extract<Response, { type: T }>;
}
function open(bytes: Uint8Array) {
    const { result } = call({ type: "open", uri: "file:///fixture.eff", bytes }, "opened");
    if (result.sessionId) opened.push(result.sessionId);
    const session = sessionStore.get(result.sessionId);
    if (!session) throw new Error(result.errors.join("; "));
    return { result, session };
}
describe("EFF through the core", () => {
    beforeAll(async () =>
        configureCore(await instantiateCore(fs.readFileSync(path.join(ROOT, "binary/wasm/formats-ie.wasm")))),
    );
    afterEach(() => {
        for (const sessionId of opened.splice(0)) dispatch({ type: "close", sessionId });
    });
    afterAll(() => configureCore(undefined));
    test("edits only duration, saves and reopens, with undo and redo", () => {
        const { session } = open(fixture);
        expect(session.core).toBeDefined();
        const field = session.model.nodes.find((n) => n.namePath.join("/") === "EFF Body/Duration");
        if (!field) throw new Error("No duration field");
        call({ type: "editField", sessionId: session.id, nodeId: field.id, value: 7 }, "edited");
        const expected = new Uint8Array(fixture);
        new DataView(expected.buffer).setUint32(0x28, 7, true);
        const saved = call({ type: "serialize", sessionId: session.id }, "serialized").bytes;
        expect(saved).toEqual(expected);
        expect(open(saved).session.core?.doc.get(1, 0, "duration")).toEqual({ kind: "int", value: 7 });
        call({ type: "undo", sessionId: session.id }, "structure");
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(fixture);
        call({ type: "redo", sessionId: session.id }, "structure");
        expect(call({ type: "serialize", sessionId: session.id }, "serialized").bytes).toEqual(expected);
    });
    test("locks a truncated body and refuses save without changing the file", () => {
        const bytes = fixture.slice(0, 128);
        const { result, session } = open(bytes);
        expect(session.core).toBeDefined();
        expect(result.errors.join(" ")).toContain("EFF effect needs 264 bytes");
        expect(result.rootWindow.find((r) => r.name === "EFF Body")).toMatchObject({ editingLocked: true });
        expect(dispatch({ type: "serialize", sessionId: session.id }).type).toBe("error");
        expect(session.core?.doc.bytes()).toEqual(bytes);
    });
});
