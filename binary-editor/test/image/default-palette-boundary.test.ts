import { expect, test, vi } from "vitest";

test("rejects a default palette packet without a palette", async () => {
    vi.resetModules();
    const { defaultCore } = await import("@bgforge/binary/core");
    const packet = new Uint8Array(defaultCore().imageDefaultPalette());
    new DataView(packet.buffer).setUint32(20, 0, true);
    const mocked = vi.spyOn(defaultCore(), "imageDefaultPalette").mockReturnValue(packet);
    try {
        await expect(import("../../src/image/palette/default-palette.ts")).rejects.toThrow(
            "Default Fallout palette is unavailable",
        );
    } finally {
        mocked.mockRestore();
        vi.resetModules();
    }
});
