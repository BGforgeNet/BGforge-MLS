# TD and TBAF oracle

`baseline.json` freezes authored sources, source-file wrapper inputs, dependency snapshots and package manifests,
compiler versions, transformation options, output strings, warnings, refusals, generated-line maps and raw-source
dialog models. The corpus manifest retains physical-path aliases and content digests so duplicate copies do not
count as distinct language coverage. These fixtures belong here because tests must work without a mod checkout
or a temporary capture directory.

Identities under `/fixture` replace the physical fixture root. `/corpus/sibling` records duplicate checkout paths.
Transient test directories have stable logical identities. Output formatting, numeric spelling and source text
are preserved. JSON null entries in generated-line maps mean unmapped lines; the TypeScript API uses undefined
for those slots. Baseline refusal lines are one-based. Generated-line origins are zero-based. Source-dialog edit
ranges and the statement offsets in `syntax` count UTF-16 code units.

`resolution.json` freezes the shared bundler's observable behavior on small module graphs. It includes declaration
precedence, package exports, aliases, named re-exports, defaults, collisions, repeated imports, enums, missing
modules, dead code and side-effect order. Its `files` inventory is the host's complete graph for each example.
The portable parser retains original source and does not perform these bundling transformations.

The differential helper passes the same entry bytes, identity, snapshots and translation policy to both adapters.
The imported-state provenance case includes the dependency's original source snapshot as captured by the
declaration check. This snapshot supplies the graph input; its frozen output and metadata are unchanged.
Tests compare output strings exactly and structured results through their JSON representation. The native parser
and core wasm compare source spans against the TypeScript statement oracle. The asynchronous fake host returns
snapshots from memory; the wasm module imports no filesystem or process API.
