import { vi } from "vitest";

vi.mock("../src/td/dialog-source", async () => {
    const { coreSourceParsers } = await import("../../crates/transform-core/test/td-source-helpers");
    return { parseTDSource: coreSourceParsers[0][1] };
});

import "./td-dialog-source.test";
import "./td-dialog-edit.test";
import "./td-dialog-ids.test";
import "./dialog-writeback-roundtrip.test";
import "../../client/test/dialog-cross-language-parity-d.test";
