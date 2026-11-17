# Transform transport

`@bgforge/transform-core` owns the portable TD/TBAF wasm ABI, snapshot requests,
results, diagnostics and original-buffer TD source parser. It loads wasm through
`@bgforge/binary/wasm` and has no filesystem or Node imports.

Node callers use `defaultTransformCore()` and adapt results to the public
transpiler API. Browser workers use `createTransformCore(bytes)` with bytes supplied
by their host. Both use the same core calls and validate the returned envelopes.
The browser worker protocol and asynchronous workspace reads belong to the client;
Node package resolution and output adaptation belong to transpilers.

The source package is bundled into its consumers. Run `pnpm core:build` before
tests, `pnpm test:project transform-transport` for transport checks, and
`pnpm exec tsc --project transform-core/tsconfig.json` for its typecheck.
