/**
 * Runs the built wasm core against the boundary `binary/src/core/boundary.ts` declares: one module instance for the
 * file, every call made through the raw C ABI as a host makes it. Each test opens its own document.
 */
import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import {
    Status,
    type CoreExports,
    type CoreInfo,
    type Diagnostic,
    type DocState,
    type Journal,
    type Layout,
    type Opened,
    type OpResult,
} from "../../src/core/boundary";

const REPO_ROOT = path.resolve(import.meta.dirname, "../../..");
const MODULE = path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm");
const SPEC = path.join(REPO_ROOT, "crates/formats-ie/spec/itm.json");
/** Equipping effects [0, 1), ability 0 effects [1, 3), ability 1 effects [3, 4); already in canonical layout. */
const FIXTURE = path.join(REPO_ROOT, "crates/formats-ie/tests/fixtures/two-abilities.itm");

/** The one member of Node's `WebAssembly` global this file calls. */
interface WebAssemblyGlobal {
    instantiate(bytes: Uint8Array, imports: object): Promise<{ instance: { exports: object } }>;
}

interface Reply {
    readonly status: Status;
    readonly out: Uint8Array;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let core: CoreExports;

/** Copies each input into module memory, calls with each one's pointer and length in turn, frees them, copies the output. */
function invoke(inputs: readonly Uint8Array[], call: (...args: number[]) => number): Reply {
    const blocks = inputs.map((input): [number, number] => {
        const at = core.alloc(input.length);
        new Uint8Array(core.memory.buffer, at, input.length).set(input);
        return [at, input.length];
    });
    // The module returns one of the boundary's Status values; the assertions below check which.
    const status = call(...blocks.flat()) as Status;
    for (const [at, length] of blocks) core.dealloc(at, length);
    return { status, out: new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()).slice() };
}

/** The output as JSON of the type the boundary declares for this reply; the assertions check its shape. */
function json<T>(reply: Reply): T {
    return JSON.parse(decoder.decode(reply.out)) as T;
}

function text(reply: Reply): string {
    return decoder.decode(reply.out);
}

function openItm(input: Uint8Array): Reply {
    return invoke([input, encoder.encode("itm")], (b, n, f, m) => core.doc_open(b, n, f, m));
}

function open(input: Uint8Array): Opened {
    const reply = openItm(input);
    expect(reply.status).toBe(Status.Ok);
    return json<Opened>(reply);
}

function bytes(handle: number): Reply {
    return invoke([], () => core.doc_bytes(handle));
}

function journal(handle: number): Journal {
    return json<Journal>(invoke([], () => core.doc_journal(handle)));
}

function setField(handle: number, section: number, name: string, value: unknown): Reply {
    return invoke([encoder.encode(name), encoder.encode(JSON.stringify(value))], (p, n, v, m) =>
        core.doc_set(handle, section, 0, p, n, v, m),
    );
}

function op(handle: number, value: unknown): Reply {
    return invoke([encoder.encode(typeof value === "string" ? value : JSON.stringify(value))], (p, n) =>
        core.doc_op(handle, p, n),
    );
}

const fixture = fs.readFileSync(FIXTURE);

const fixtureLayout: Layout = {
    sections: [
        { id: 0, name: "header", recordSize: 114, state: "readable", offset: 0, count: 1 },
        { id: 1, name: "abilities", recordSize: 56, state: "readable", offset: 114, count: 2 },
        { id: 2, name: "effects", recordSize: 48, state: "readable", offset: 226, count: 4 },
    ],
    effectRanges: [
        { ownerSection: 0, ownerIndex: 0, start: 0, count: 1 },
        { ownerSection: 1, ownerIndex: 0, start: 1, count: 2 },
        { ownerSection: 1, ownerIndex: 1, start: 3, count: 1 },
    ],
    structureEditable: true,
};

describe.skipIf(!builtArtifactsPresent([MODULE], "pnpm core:build"))("wasm core exports", () => {
    beforeAll(async () => {
        // This package's tsconfig carries no WebAssembly lib, so the global is typed here by the member used; Node
        // always provides it.
        const webAssembly = (globalThis as unknown as { WebAssembly: WebAssemblyGlobal }).WebAssembly;
        const { instance } = await webAssembly.instantiate(fs.readFileSync(MODULE), {});
        // The export table is what the boundary declares; the tests below fail on any export it lacks.
        core = instance.exports as CoreExports;
    });

    test("consuming image open returns binary tables and retains its input allocation", () => {
        const frameSource = new Uint8Array(75);
        frameSource[3] = 4;
        frameSource[9] = 1;
        frameSource[63] = 1;
        frameSource[65] = 1;
        frameSource[69] = 1;
        frameSource[74] = 7;
        const at = core.alloc(frameSource.length);
        new Uint8Array(core.memory.buffer, at, frameSource.length).set(frameSource);
        // The consuming call owns the block on success and refusal; it must not go through invoke's dealloc.
        expect(core.image_open_owned(at, frameSource.length, 1)).toBe(Status.Ok);
        const packet = new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()).slice();
        expect(packet.subarray(0, 4)).toEqual(new Uint8Array([70, 77, 84, 49]));
        const handle = new DataView(packet.buffer).getUint32(8, true);
        const words = new Uint8Array(4);
        const frames = invoke([words], (p, n) => core.image_frames(handle, p, n, 0));
        expect(frames.status).toBe(Status.Ok);
        expect(frames.out.subarray(72)).toEqual(new Uint8Array([7]));
        expect(invoke([], () => core.image_free(handle)).status).toBe(Status.Ok);
    });

    test("the default image palette is an owned packet without a document handle", () => {
        const reply = invoke([], () => core.image_default_palette());
        expect(reply.status).toBe(Status.Ok);
        expect(reply.out.subarray(0, 4)).toEqual(new Uint8Array([73, 77, 71, 49]));
        expect(reply.out.length).toBe(1056);
        expect(reply.out.subarray(32, 36)).toEqual(new Uint8Array([255, 255, 255, 255]));
        const saved = new Uint8Array(reply.out);
        invoke([], () => core.core_info());
        expect(reply.out).toEqual(saved);
    });

    test("core_info lists the supported formats with their spec hashes and sections", () => {
        const reply = invoke([], () => core.core_info());
        expect(reply.status).toBe(Status.Ok);
        const spec = JSON.parse(fs.readFileSync(SPEC, "utf8")) as { hash: string };
        const effSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "eff.json"), "utf8")) as {
            hash: string;
        };
        const splSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "spl.json"), "utf8")) as {
            hash: string;
        };
        const creSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "cre.json"), "utf8")) as {
            hash: string;
        };
        expect(json<CoreInfo>(reply)).toEqual({
            textSpecs: expect.any(Array),
            tlkSpec: expect.any(String),
            formats: [
                {
                    id: "itm",
                    specHash: spec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 114 },
                        { id: 1, name: "abilities", recordSize: 56 },
                        { id: 2, name: "effects", recordSize: 48 },
                    ],
                },
                {
                    id: "spl",
                    specHash: splSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 114 },
                        { id: 1, name: "abilities", recordSize: 40 },
                        { id: 2, name: "effects", recordSize: 48 },
                    ],
                },
                {
                    id: "eff",
                    specHash: effSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 8 },
                        { id: 1, name: "effects", recordSize: 264 },
                    ],
                },
                {
                    id: "cre",
                    specHash: creSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 724 },
                        { id: 1, name: "knownSpells", recordSize: 12 },
                        { id: 2, name: "spellMemInfo", recordSize: 16 },
                        { id: 3, name: "memorizedSpells", recordSize: 12 },
                        { id: 4, name: "effects", recordSize: 48 },
                        { id: 5, name: "items", recordSize: 20 },
                        { id: 6, name: "itemSlots", recordSize: 2 },
                    ],
                },
            ],
        });
    });

    test("an open ITM reports its layout, its bytes, and writes them back unchanged", () => {
        const opened = open(fixture);
        expect(opened.layout).toEqual(fixtureLayout);
        expect(opened.diagnostics).toEqual([]);
        const read = bytes(opened.handle);
        expect(read.status).toBe(Status.Ok);
        expect(Buffer.from(read.out)).toEqual(fixture);
        // The fixture is canonical (the Rust encode tests pin that it encodes to itself), so a write returns it.
        const written = invoke([], () => core.doc_write(opened.handle));
        expect(written.status).toBe(Status.Ok);
        expect(Buffer.from(written.out)).toEqual(fixture);
    });

    test("a set is undone back to the exact bytes and the journal follows", () => {
        const { handle } = open(fixture);
        expect(journal(handle)).toEqual({ dirty: false, canUndo: false, canRedo: false });
        const set = setField(handle, 0, "price", { kind: "int", value: 99 });
        expect(set.status).toBe(Status.Ok);
        expect(set.out.length).toBe(0);
        const changed = bytes(handle).out;
        expect(new DataView(changed.buffer).getUint32(0x34, true)).toBe(99);
        expect(journal(handle)).toEqual({ dirty: true, canUndo: true, canRedo: false });

        const undone = invoke([], () => core.doc_undo(handle));
        expect(undone.status).toBe(Status.Ok);
        expect(json<DocState>(undone)).toEqual({ layout: fixtureLayout, diagnostics: [] });
        expect(Buffer.from(bytes(handle).out)).toEqual(fixture);
        expect(journal(handle)).toEqual({ dirty: false, canUndo: false, canRedo: true });
    });

    test("a refused set changes nothing and returns one diagnostic", () => {
        const { handle } = open(fixture);
        const reply = setField(handle, 0, "extendedHeadersCount", { kind: "int", value: 1 });
        expect(reply.status).toBe(Status.Refused);
        const diagnostics = json<Diagnostic[]>(reply);
        expect(diagnostics.length).toBe(1);
        const [{ severity, code, path: at }] = diagnostics as [Diagnostic];
        expect({ severity, code, path: at }).toEqual({
            severity: "error",
            code: "readonly",
            path: { section: 0, field: "extendedHeadersCount" },
        });
        expect(Buffer.from(bytes(handle).out)).toEqual(fixture);
        expect(journal(handle)).toEqual({ dirty: false, canUndo: false, canRedo: false });
    });

    test("a freed handle is stale, and its slot comes back under the next generation", () => {
        const { handle } = open(fixture);
        const freed = invoke([], () => core.doc_free(handle));
        expect(freed.status).toBe(Status.Ok);
        expect(freed.out.length).toBe(0);
        const stale = bytes(handle);
        expect(stale.status).toBe(Status.BadHandle);
        const hex = `0x${handle.toString(16).padStart(8, "0")}`;
        expect(text(stale)).toBe(`document handle ${hex} is freed, stale or never issued`);
        // The freed slot is the next one taken: same index in the low 16 bits, generation one higher.
        const reopened = open(fixture);
        expect(reopened.handle).toBe(handle + 0x1_0000);
        expect(bytes(handle).status).toBe(Status.BadHandle);
    });

    test("bytes that are not an ITM are refused with one not-format diagnostic", () => {
        const reply = openItm(encoder.encode("CRE V1.0"));
        expect(reply.status).toBe(Status.Refused);
        const diagnostics = json<Diagnostic[]>(reply);
        expect(diagnostics.map(({ severity, code, path: at }) => ({ severity, code, at }))).toEqual([
            { severity: "error", code: "not-format", at: undefined },
        ]);
    });

    test("addChild on the header appends an equipping effect and moves the ability ranges", () => {
        const { handle } = open(fixture);
        const reply = op(handle, { op: "addChild", ownerSection: 0, ownerIndex: 0, section: 2 });
        expect(reply.status).toBe(Status.Ok);
        expect(json<OpResult>(reply)).toEqual({
            layout: {
                ...fixtureLayout,
                sections: [
                    fixtureLayout.sections[0],
                    fixtureLayout.sections[1],
                    { id: 2, name: "effects", recordSize: 48, state: "readable", offset: 226, count: 5 },
                ],
                effectRanges: [
                    { ownerSection: 0, ownerIndex: 0, start: 0, count: 2 },
                    { ownerSection: 1, ownerIndex: 0, start: 2, count: 2 },
                    { ownerSection: 1, ownerIndex: 1, start: 4, count: 1 },
                ],
            },
            index: 1,
        });
        expect(bytes(handle).out.length).toBe(fixture.length + 48);
    });

    test("an op that is not JSON is bad input and changes nothing", () => {
        const { handle } = open(fixture);
        const reply = op(handle, "{");
        expect(reply.status).toBe(Status.BadInput);
        expect(text(reply)).toMatch(/^the op is not valid JSON for it: EOF while parsing an object/);
        expect(Buffer.from(bytes(handle).out)).toEqual(fixture);
    });
});
