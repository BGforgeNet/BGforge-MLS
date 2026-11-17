# @bgforge/binary

Library and CLI for parsing and serialising:

- Fallout `.pro` (prototype) and `.map` (savegame/map) files.
- Infinity Engine `.itm` (item) and `.spl` (spell) v1 files, `.eff` (effect) v2 files, `.cre` (creature) v1 files,
  and `.dlg` (dialog) v1 files.

Round-trips bytes <-> structured data <-> canonical JSON snapshots, suitable for
diff-friendly version control of binary fixtures and for the BGforge MLS
binary editor.

`@bgforge/binary/wasm` exports the encoded core module for portable transport
bundles, including `@bgforge/transform-core`. Hosts can also supply installed wasm
bytes rather than embedding the encoded module.

ITM, SPL, EFF and CRE use the bundled Rust core for parsing, writing and structural edits.
`itmParser`, `splParser`, `effParser` and `creParser` remain synchronous and need no initialization or separate wasm download.
The editor uses the core's undo journal. Their snapshots keep
their existing JSON shape; loading reconstructs the records in the core, including raw string bytes and effect
ownership. Malformed sections open with diagnostics while readable fields remain available; an unreadable
section prevents saving. EFF preserves trailing bytes with a warning; a truncated effect opens for inspection
and cannot be saved. Its snapshot loader recomputes informational findings without rejecting older snapshots
that lack those warnings.

Installed IDS and 2DA lookups use the same core. They preserve ordered aliases, archive duplicate precedence,
row indices and Windows-1252/XOR decoding. Damaged rows produce source diagnostics without hiding readable names
or cells. The packaged `@bgforge/binary/core` entry also serves 2DA formatting and UTF-16 semantic spans.

TLK wire reads, validation, encoding and append use the same core. File-backed display reads retain only the
header until a strref is requested; search loads raw entries in batches. Hosts keep their existing character
decoding, NUL trimming and search behavior. Raw sound bytes, flags, variance fields and unchanged file bytes
survive encoding. A damaged table opens with diagnostics; unsafe output refuses without changing it.

The core entry also provides TRA entry views, formatting and surgical edit plans. Hosts keep character
decoding and exact source strings. Reads preserve ordered entries and reference resolution; edits retain
female text, sounds and untouched trivia. Syntax diagnostics in the language server still use tree-sitter.

Creature edits preserve memorization ownership and inventory-slot references. Known spells, memorized spells,
memorization rows, items and either effect version use core operations. A creature with an empty section's offset
past the file end opens with a warning. Damaged memorization ranges retain their readable fields and offer safe
repairs; an unreadable section disables structural edits and prevents saving.

## Install

```bash
pnpm add @bgforge/binary
```

Requires Node 22 or newer.

## Library API

Pick a parser by file extension, parse bytes, and round-trip through a
canonical JSON snapshot:

```ts
import { readFileSync, writeFileSync } from "node:fs";
import { parserRegistry, createBinaryJsonSnapshot, parseBinaryJsonSnapshot } from "@bgforge/binary";

const parser = parserRegistry.getByExtension(".pro");
if (!parser) throw new Error("unsupported extension");

// Bytes -> structured ParseResult.
const bytes = readFileSync("scout.pro");
const result = parser.parse(new Uint8Array(bytes));

// ParseResult -> canonical JSON snapshot (diff-friendly, version-controllable).
const snapshot = createBinaryJsonSnapshot(result);
writeFileSync("scout.pro.json", snapshot);

// JSON snapshot -> ParseResult -> bytes.
const reloaded = parseBinaryJsonSnapshot(snapshot);
const out = parser.serialize?.(reloaded);
if (out) writeFileSync("scout-out.pro", out);
```

The same pattern works for `.map`, `.itm`, `.spl`, `.eff`, `.cre`, and `.dlg`. To load a
JSON snapshot directly from disk, use `loadBinaryJsonSnapshot(jsonText, options)`.

`.dlg` additionally exposes `buildDlg(input)` and `toDlgBuildInput(bytes)`, which build a dialog from its
content rather than re-emitting one over its own bytes - the path an edit that changes a trigger or action
string has to take, since that moves every offset after it.

Public exports also include parser types (`BinaryParser`, `ParseOptions`,
`ParseResult`, `ParsedField`, `ParsedGroup`, `ParseOpaqueRange`),
format-adapter registration, and presentation-schema lookups.

## `fgbin` CLI

```
fgbin <file.pro|file.map|file.itm|file.spl|file.eff|file.cre|file.dlg|dir> [--save] [--check] [--load] [--parse-only] [--graceful-map] [--proto-dir <dir>] [-r] [-q] [--jobs <n>] [--exclude-from <path>] [--exclude-base <dir>]
fgbin --extensions
```

With no mode flag, the JSON snapshot is printed to stdout.

- `--save` - write parsed JSON snapshot alongside the binary file
  (`.pro.json` / `.map.json` / `.itm.json` / `.spl.json` / `.eff.json` / `.cre.json` / `.dlg.json`)
- `--check` - exit 1 if the binary does not match its existing JSON snapshot
- `--load` - read a JSON snapshot and write the binary back out using the
  parser's native extension. Ignores `-r`, `-q`, `--jobs`, `--proto-dir` and `--graceful-map`
- `--parse-only` - parse and report errors without building the snapshot; the
  exit code is the verdict. Cannot be combined with `--save`, `--check` or `--load`
- `--graceful-map` - opt into permissive MAP boundary guessing for ambiguous
  files (default is strict). Not used by `--load`: a MAP snapshot reloads
  permissively only when it carries an `objects-tail` opaque range
- `--proto-dir <dir>` - load MAP object-subtype overrides from
  `<dir>/{items,scenery}` instead of the default sibling `<mapDir>/../proto/`.
  Affects MAP inputs only; exits 1 if `<dir>` is missing
- `-r` - recurse into directories
- `-q` - quiet mode (suppress summary)
- `--jobs <n>` - process a directory's files with N parallel workers
- `--exclude-from <path>` - skip the files listed in `<path>` (`#` comments and
  blank lines ignored)
- `--exclude-base <dir>` - resolve `--exclude-from` entries against `<dir>`
  instead of the target
- `--extensions` - print the supported file extensions, one per line, and exit

## Supported file types

- `.pro` - Fallout 1/2 prototype files (items, critters, scenery, walls, tiles, misc).
- `.map` - Fallout 1/2 savegame/map files.
- `.itm` - Infinity Engine item files (v1: BG1, BG2, IWD).
- `.spl` - Infinity Engine spell files (v1: BG1, BG2, IWD).
- `.eff` - Infinity Engine sub-effect files (v2: BG2EE, IWDEE).
- `.cre` - Infinity Engine creature files (v1: BG1, BG2, BGEE).
- `.dlg` - Infinity Engine dialog files (v1, both header lengths: BG1, BG2, EE).
