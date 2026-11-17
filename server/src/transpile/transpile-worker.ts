/**
 * TD/TBAF core transforms and raw TD source parsing run on their own thread. The caller writes
 * outputs, reports messages, relocates diagnostics and optionally hands generated text to WeiDU.
 * TSSL parsing keeps its TypeScript path. Its compiler owns a separate instance of the shared
 * worker bundle, so a TD transform cannot queue a TSSL compile behind it.
 */

import { td, tbafWithSourceMap, TranspileError } from "@bgforge/transpile";
import { createTDSourceParser, defaultTransformCore } from "@bgforge/transform-core";
import { parseTSSLSource } from "../tssl/dialog-source";
import type { TranspileFailure, TranspileRequest, TranspileResponse } from "./transpile-worker-protocol";

export async function runTranspile(request: TranspileRequest): Promise<TranspileResponse> {
    try {
        switch (request.kind) {
            case "td": {
                const { output, warnings, sourceMap } = await td(request.filepath, request.text);
                return { id: request.id, result: { output, warnings, sourceMap } };
            }
            case "tbaf": {
                const { output, sourceMap } = await tbafWithSourceMap(request.filepath, request.text);
                // TBAF reports no orphan warnings; the empty array keeps one result shape for both.
                return { id: request.id, result: { output, warnings: [], sourceMap } };
            }
            case "parse-td":
                return { id: request.id, parsed: createTDSourceParser(defaultTransformCore())(request.text) };
            case "parse-tssl":
                // The set arrives with the request; see the protocol for why the worker cannot build it.
                return { id: request.id, parsed: parseTSSLSource(request.text, new Set(request.sideEffectFns)) };
        }
    } catch (error) {
        return { id: request.id, failure: failureOf(error) };
    }
}

function failureOf(error: unknown): TranspileFailure {
    const location = error instanceof TranspileError ? error.location : {};
    return {
        message: error instanceof Error ? error.message : String(error),
        ...location,
    };
}
