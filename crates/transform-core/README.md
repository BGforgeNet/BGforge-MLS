# Transform source service

This game-neutral crate validates TypeScript source and prepares immutable module graphs. It does not evaluate
source, lower dialogs or emit a game format. Oxc is pinned to the version already used by the workspace.

Call `Service::prepare` with an entry buffer, module snapshots, host resolutions and translation-tag policy.
A pending result contains unresolved importer/specifier pairs and validated modules. Load the requested sources
asynchronously, add their snapshots and explicit resolutions, then submit the request again. A resolution with a
null target records a missing module. The entry buffer always overrides a snapshot with the same identity.
Identities are host-assigned; package exports, aliases and physical-path normalization stay in the host.

Ready results retain original sources, statement spans and import spans. No recovered syntax tree is exposed:
both parser diagnostics and semantic syntax checks must pass. Declaration modules retain their symbols and source
but do not request runtime dependencies. Type-only imports are erased from runtime dependency discovery.

Spans are half-open UTF-8 byte ranges. Each endpoint also carries a zero-based line and UTF-16 column. CRLF is one
line break. Graph traversal is bounded and terminates cycles and repeated imports. The bounded cache checks full
content as well as revision and identity, so a reused revision cannot return stale syntax. Discovery order does
not imply evaluation or emission order.

The transform result contract carries format-labelled byte artifacts and structured source provenance. A later
dialog model can feed a binary writer or a text writer without using generated text as its intermediate form.
The raw wasm export `transform_prepare` accepts an array of requests and returns an array of these preparation
results. The native `prepare` example uses the same JSON contract over standard input and output.
