import { afterAll, beforeAll, expect, it, vi } from "vitest";

vi.mock("node:path", async (importOriginal) => {
    const original = await importOriginal<typeof import("node:path")>();
    return { ...original.win32, default: original.win32 };
});
beforeAll(() => {
    // This project shares module registries across files. Reload the host after installing its path mock.
    vi.resetModules();
});
afterAll(() => {
    vi.doUnmock("node:path");
    vi.resetModules();
});

// Hypothetical paths exercise Windows identities on any host.
const file = "C:\\mods\\hello.td";

it("keeps Windows paths in public locations and a basename in generated headers", async () => {
    const { td } = await import("../src/core-node");
    const result = await td(
        file,
        "function hello() { say(tra(1)); exit(); }\nexport default begin('HELLO', [hello]);\n",
    );
    expect(result.output).toContain("/* Generated from hello.td - do not edit */");
    expect(result.sourceMap).toContainEqual({ file, line: 0 });
    expect(result.sourceMap.filter((origin) => origin !== undefined).every((origin) => origin.file === file)).toBe(
        true,
    );
});
it("returns a Windows source identity on core refusals", async () => {
    const { td } = await import("../src/core-node");
    await expect(td(file, "alterTrans('HELLO', 1);")).rejects.toMatchObject({ location: { file, line: 1 } });
});
it("preserves a caller's forward-slash entry spelling on Windows", async () => {
    const { td } = await import("../src/core-node");
    const entry = "C:/mods/hello.td";
    const result = await td(
        entry,
        "function hello() { say(tra(1)); exit(); }\nexport default begin('HELLO', [hello]);\n",
    );
    expect(result.sourceMap).toContainEqual({ file: entry, line: 0 });
    await expect(td(entry, "alterTrans('HELLO', 1);")).rejects.toMatchObject({ location: { file: entry, line: 1 } });
});
