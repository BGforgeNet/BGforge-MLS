import { expect, it, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { setMembers, stanceIo } from "../../src/animation/set-stances";
import type { AnimationSet } from "../../src/animation/animation-index";
import { setTiles } from "../../src/animation/index";

const declaration: AnimationSet = {
    id: 0xe000,
    code: "TEST",
    name: "TEST",
    scheme: { kind: "layout" },
    prefixByArmour: new Map([[1, "TEST"]]),
    paperdollPrefix: undefined,
    layout: "actionsOrCycles",
    section: "monster_icewind",
};

it("keeps unrelated archive names outside per-set native requests", () => {
    const names = ["TESTWK", ...Array.from({ length: 5000 }, (_, index) => `OTHER${index}`)];
    const available = new Set(names);
    const io = stanceIo({
        canRead: (name) => available.has(name),
        read: () => new Uint8Array(),
        list: () => names.map((resref) => ({ resref, ext: "bam" })),
    });
    const calls = vi.spyOn(defaultCore(), "animationCall");
    try {
        expect(setMembers(declaration, 1, io.exists).map((member) => member.resref)).toEqual(["TESTWK"]);
        expect(setMembers(declaration, 1, io.exists).map((member) => member.resref)).toEqual(["TESTWK"]);
        const requests = calls.mock.calls
            .map(([, request]) => request)
            .filter((request) => request.op === "resolve-members");
        expect(requests.length).toBeGreaterThan(0);
        expect(requests.flatMap((request) => request.available).filter((name) => name.startsWith("OTHER"))).toEqual([]);
    } finally {
        calls.mockRestore();
    }
});

it("rechecks a caller's mutable existence callback", () => {
    const available = new Set<string>();
    const exists = (name: string) => available.has(name);
    expect(setMembers(declaration, 1, exists)).toEqual([]);
    available.add("TESTWK");
    expect(setMembers(declaration, 1, exists).map((member) => member.resref)).toEqual(["TESTWK"]);
});

it("excludes indexed members whose winning archive is not installed", () => {
    const io = stanceIo({
        canRead: () => false,
        read: () => new Uint8Array(),
        list: () => [{ resref: "TESTWK", ext: "bam" }],
    });
    expect(setMembers(declaration, 1, io.exists)).toEqual([]);
});

it("keeps unreadable indexed resources out of batch previews", () => {
    const io = stanceIo({
        canRead: () => false,
        read: () => new Uint8Array(),
        list: () => [{ resref: "TESTWK", ext: "bam" }],
    });
    expect(setTiles([declaration], io.exists)[0]?.resref).toBeUndefined();
});

it("records an unreadable PVRZ page as missing instead of aborting the set", () => {
    const io = stanceIo({
        canRead: () => true,
        read: () => {
            throw new Error("corrupt archive entry");
        },
    });
    expect(io.readPage?.(100)).toBeUndefined();
    expect(io.skipped).toEqual([{ resource: "MOS0100.PVRZ", reason: "corrupt archive entry" }]);
});

it("rechecks cached member probes after a game resource changes", () => {
    const available = new Set(["TESTWK"]);
    const io = stanceIo({
        canRead: (name) => available.has(name),
        read: () => new Uint8Array(),
        list: () => [...available].map((resref) => ({ resref, ext: "bam" })),
    });
    expect(setMembers(declaration, 1, io.exists).map((member) => member.resref)).toEqual(["TESTWK"]);
    available.delete("TESTWK");
    available.add("TESTSD");
    expect(setMembers(declaration, 1, io.exists).map((member) => member.resref)).toEqual(["TESTSD"]);
});

it("refreshes the inventory of batch previews after a game resource changes", () => {
    const available = new Set(["TESTWK"]);
    const io = stanceIo({
        canRead: (name) => available.has(name),
        read: () => new Uint8Array(),
        list: () => [...available].map((resref) => ({ resref, ext: "bam" })),
    });
    expect(setTiles([declaration], io.exists)[0]?.resref).toBe("TESTWK");
    available.delete("TESTWK");
    available.add("TESTSD");
    expect(setTiles([declaration], io.exists)[0]?.resref).toBe("TESTSD");
});

it("projects a gallery's previews in one native request", () => {
    const io = stanceIo({
        canRead: (name) => name === "TESTWK",
        read: () => new Uint8Array(),
        list: () => [{ resref: "TESTWK", ext: "bam" }],
    });
    const calls = vi.spyOn(defaultCore(), "animationCall");
    try {
        const tiles = setTiles([declaration, { ...declaration, id: 0xe001 }], io.exists);
        expect(tiles.map((tile) => tile.resref)).toEqual(["TESTWK", "TESTWK"]);
        expect(calls.mock.calls.map(([, request]) => request.op)).toEqual(["previews"]);
    } finally {
        calls.mockRestore();
    }
});

it("projects gallery previews without an inventory, including a missing preview", () => {
    expect(setTiles([declaration], (name) => name === "TESTWK")[0]?.resref).toBe("TESTWK");
    expect(setTiles([declaration], () => false)[0]?.resref).toBeUndefined();
    expect(setTiles([{ ...declaration, prefixByArmour: new Map() }], () => false)[0]?.resref).toBeUndefined();
});
