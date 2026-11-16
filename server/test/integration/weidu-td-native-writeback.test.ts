import { vi } from "vitest";

vi.mock("../../src/td/dialog-source", async () => {
    const { coreSourceParsers } = await import("../../../crates/transform-core/test/td-source-helpers");
    return { parseTDSource: coreSourceParsers[0][1] };
});

import "./weidu-td-writeback.test";
