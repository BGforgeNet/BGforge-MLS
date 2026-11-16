import { vi } from "vitest";

vi.mock("../../src/td/dialog-source", async () => {
    const { wasmSourceModel } = await import("../../../crates/transform-core/test/td-source-helpers");
    return { parseTDSource: wasmSourceModel };
});

import "./weidu-td-writeback.test";
