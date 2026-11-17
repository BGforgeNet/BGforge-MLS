import { callTransform, defaultTransformCore, type TransformResult } from "../../transform-core/src/index";
type Core = ReturnType<typeof defaultTransformCore> & { transform_evaluate(pointer: number, length: number): number };
export function evaluate(source: string): unknown {
    const core = defaultTransformCore() as Core;
    const data = new TextEncoder().encode(
        JSON.stringify([{ source: { id: "/virtual/value.td", revision: "1", text: source }, binding: "result" }]),
    );
    const pointer = core.alloc(data.length);
    try {
        new Uint8Array(core.memory.buffer, pointer, data.length).set(data);
        const status = core.transform_evaluate(pointer, data.length);
        const text = new TextDecoder().decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        if (status !== 0) throw new Error(text);
        const result = JSON.parse(text) as { status: string; value?: unknown; diagnostics?: { message: string }[] }[];
        const item = result[0];
        if (item?.status !== "value") throw new Error(item?.diagnostics?.[0]?.message ?? "Missing value");
        return item.value;
    } finally {
        core.dealloc(pointer, data.length);
    }
}
export function compile(
    kind: "td" | "tbaf",
    source: string,
    file = `/virtual/test.${kind}`,
): Extract<TransformResult, { status: "success" }> {
    const result = callTransform(defaultTransformCore(), kind, {
        entry: { id: file, revision: "1", text: source },
        modules: [],
        resolutions: [],
        translation: { policy: "source" },
    });
    if (result.status === "refused") throw new Error(result.diagnostics[0]?.message ?? "Missing diagnostic");
    if (result.status !== "success") throw new Error("Unexpected import");
    return result;
}
export function emit(kind: "td" | "tbaf", source: string): string {
    return new TextDecoder().decode(Uint8Array.from(compile(kind, source).artifacts[0]?.bytes ?? []));
}

/** Observes emitted D state headers rather than a private lowering representation. */
export function observeTD(source: string) {
    const result = compile("td", source);
    const output = new TextDecoder().decode(Uint8Array.from(result.artifacts[0]?.bytes ?? []));
    const constructs: { type: string; states: { label: string }[] }[] = [];
    for (const line of output.split("\n")) {
        const construct = /^(BEGIN|APPEND(?:_EARLY)?)\b/.exec(line);
        if (construct) constructs.push({ type: construct[1] === "BEGIN" ? "begin" : "append", states: [] });
        const state = /^( *)IF(?: WEIGHT #-?\d+)? ~[^~]*~ (\S+)\s*$/.exec(line);
        const current = constructs.at(-1);
        if (state && current && state[1]!.length === (current.type === "begin" ? 0 : 4))
            current.states.push({ label: state[2]! });
    }
    return {
        constructs,
        warnings: result.warnings.map((warning) => ({
            message: warning.message,
            line: warning.span.start.line + 1,
            columnStart: warning.span.start.column,
            columnEnd: warning.span.end.column,
        })),
    };
}
