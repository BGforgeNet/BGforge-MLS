# Changelog

Notable changes to `@bgforge/binary` (the library and the `fgbin` CLI). Binary-editor UI changes ship in the extension changelog, not here.

## Unreleased

### Changed

- TRA entry views, formatting and source-copy edit plans use the Rust core, preserving host decoding and trivia.

- TLK wire reads, validation, encoding and installer appends use the Rust core. Hosts preserve character decoding,
  search and encoding defaults; damaged tables retain readable entries with diagnostics.

- CRE uses the Rust core throughout the library, CLI and editor, including spellbook, item-slot and effect edits. Snapshots retain their shape. Damaged ranges open with diagnostics and safe repairs; unreadable sections prevent saving.
- ITM uses the Rust core throughout the library, CLI and editor, preserving JSON snapshots and opening malformed sections with diagnostics.
- SPL uses the same Rust header, ability and effect machinery as ITM throughout the library, CLI and editor. JSON snapshots retain their shape; damaged files open with diagnostics, and unreadable sections prevent saving.
- EFF uses the Rust core throughout the library, CLI and editor, sharing effect field tables with ITM and SPL. Trailing bytes survive writes and JSON snapshots; truncated effects open with diagnostics and refuse saving.

## 0.10.0

### Added

- `openGame` takes `onWarning`, which receives a warning the library carries on past: an IDS or 2DA table
  holding bytes outside ASCII, read as windows-1252 whatever the TLK encoding is, is reported once per table.

### Changed

- `createBinaryJsonSnapshot` and `loadBinaryJsonSnapshot` refuse a format with no registered format adapter
  (`No format adapter is registered for format "<id>"`) instead of writing or reading a generic display-tree
  snapshot. Every built-in format registers one.
- A `weidu.conf`, `baldur.ini`, `lang` folder or other folder of the game that is present but unreadable is refused
  by name (`Cannot read <path>: EACCES`, `Cannot list <path>: EACCES`) instead of being treated as absent.
- `Tlk.search` refuses an entry whose text runs past the end of the file, as `Tlk.get` does, instead of matching
  the text cut short; both name the entry.

### Fixed

- Opening a BIF or TLK closes the file when it refuses it. A game read a corrupt BIF again on every read of a
  resource in it, leaving a file descriptor open each time; it now keeps the refusal.
- `fgbin --load` reads the snapshot named on the command line, not the value of a flag before it:
  `fgbin --load --proto-dir <dir> file.json` used to read `<dir>`. `--help` says which options `--load` ignores.
- `fgbin --help` lists every option in its usage line.
- `fgbin` reads a hyphenated no-value flag such as `--parse-only`, `--graceful-map` or `--save-and-check` correctly
  when a file follows it; before, the flag swallowed the file and the run failed with "No file or directory
  specified". A flag it does not know is refused by name.

## 0.9.0

### Changed

- Requires Node 22 or newer, up from 20.
- Every refusal to open or read a KEY, BIF or TLK file names the file.
- A game table (IDS or 2DA) or an override folder that is present but unreadable is refused by name, instead of
  being treated as absent.

### Fixed

- `fgbin` refuses `--save-and-check` and `--check-idempotency` with an error instead of accepting them and
  printing the snapshot to stdout; neither was ever implemented for binary files.
- A compressed BIF that ends early, a block past the file's end, or a filename length past it is refused,
  instead of reading truncated data.
- A DLG JSON snapshot whose rebuilt text block would exceed the DLG size limit is refused before the memory for it
  is allocated.
- `readAuxFile` refuses a name that is not a plain file name, as `writeAuxFile` already did, and the check that a
  name stays inside the game folder treats a backslash as a separator.

## 0.8.0

### Removed

Breaking: the package-root entry point no longer re-exports these. Each is either an internal helper of
the display/presentation layer or already reachable through the `./archive` entry point.

- Display and presentation helpers: `resolveDisplayValue`, `resolveEnumLookup`, `resolveFlagLookup`,
  `resolveStoredFieldValue`, `resolveRawValueFromDisplay`, `formatEnumDisplayValue`, `toNumericOptionMap`,
  `createSemanticFieldKeyFromId`, `isFlagActive`, `isCharAllowedInCharset` and `validateNumericValue`.
  `resolveFieldPresentation`, `resolveStringCharset`, `isStringAllowedInCharset`, `getNumericTypeRange`
  and `getDomainRange` remain.
- `parseBif`, `parseTlk` and `engineOverrideFolders`: import them from `@bgforge/binary/archive`.
- `DEFAULT_ENGINE`: `opcodeReading` and `engineForFlavour` own the engine match and its fallback.
- The optional `isStructuralFieldId` and `buildStructuralTransitionBytes` hooks of `BinaryFormatAdapter`, and
  the PRO adapter's implementation of them. Nothing in the repository called them.

### Fixed

- `fgbin --jobs` passes `--proto-dir` to its workers. They used to run without the override.

### Changed

- `Game.write` and `Game.writeAuxFile` throw on a name that is not a plain file name - empty, `.`, `..`, or
  containing a path separator - instead of joining it under the game folder.
- A flag-array entry the schema rejects is named in the error, with the reason: not a flag table key nor a
  `bit<N>` position, a position past the codec word, or a position a named flag already occupies.
- Graceful MAP parsing tries the script count the file declares before scoring every candidate, and a MAP
  canonical document is validated once rather than on every serialize and structure operation.

## 0.7.0

### Added

- DLG support, alongside the other formats: `readDlg`, `buildDlg`, `toDlgBuildInput` and `serializeDlg`,
  the `Dlg`, `DlgState`, `DlgTransition` and `DlgBuildInput` types, and `DlgTransitionFlag`. `dlgParser`
  is registered with the parser registry, so `fgbin` reads and writes a `.dlg` through the same canonical
  JSON snapshot round-trip as the rest. A document that does not fit the file it came from is refused
  rather than truncated.
- `Tlk.search(query, options)` finds entries by what they say, returning `TlkMatch[]` in strref order and
  capped by `TlkSearchOptions.limit` (100 by default). The first call yields to the event loop as it
  decodes, so a caller on a UI thread is not frozen; later searches are answered from the built table.
- `Game.looseFile(resref, type, { folder })` gives the loose file a `write` would replace, or `undefined`
  when it would create one - what a caller needs to confirm a destructive overwrite. `Game.auxFile(fileName)`
  answers the same for an auxiliary file.
- `Game.idsAll(resref)` gives every row of an IDS table keyed by value, for the values a table names more
  than once; `ids` keeps only one. `parseIdsAll` is exported beside `parseIds`.
- `./archive` is an entry point of its own, for a consumer that wants the KEY/BIF/TLK/IDS/2DA surface
  without the format parsers.

### Fixed

- An IDS identifier is read to the end of its line rather than to its first token, so a table that
  annotates a value in prose keeps its rows. `MISSILE.IDS` was worst hit: 250 of its 279 rows were dropped
  while the table still reported as present.

### Changed

- `openGame` returns markedly sooner on a full Enhanced Edition install: `chitin.key` is indexed lazily
  instead of every lookup being built up front.
- Parsing and validating are faster on large files, MAP most of all.

## 0.6.1

### Changed

- `stringifyKeys` and `compileFlagTable` memoize on the identity of the spec table they are given, and
  `slugifyCodedName` and `humanize` on their input string. A display walk re-derived the same handful of
  tables and names once per field instance, which on a large MAP was most of the parse time. The
  memoized results are frozen and shared between callers, so a consumer that assigned into a returned
  option table now gets a `TypeError` instead of silently editing every other record's copy.

### Fixed

- `fgbin --help` prints the help text once. It was registered with the argument parser and printed again
  by hand, so every invocation emitted two copies, the first with a stray colon appended.

## 0.6.0

### Added

- `parse2daTable(bytes)` reads a 2DA into its column names plus per-row cells (`TwoDaTable`, `TwoDaRow`).
  The row name is kept out of `cells`, so `columns.indexOf(name)` addresses the right cell.
- `FlagsRef` declares what a bitfield's individual bits refer to outside the file, where `ExternalRef`
  names what a field's value means. Its one kind, `itmKitUsability`, gives which quarter of the 32-bit kit
  mask a byte holds, for widening a bit to the mask `KITLIST.2DA`'s `UNUSABLE` column is keyed by.
  Many-to-one: the Enhanced Editions' kits reuse masks, so a bit does not name a single kit.

### Fixed

- An Infinity Engine projectile is named as one instead of reported as an unknown object type. Read as a
  Fallout prototype, its `PRO ` signature was object type 0x50; the two formats are disjoint at byte 0.

## 0.5.0

### Added

- Infinity Engine game archives: `openGame(dir)` reads an installed game through its `chitin.key` -
  BIF archives (plain, `BIF `, and BIFC compression), `dialog.tlk` strings, IDS and 2DA tables - with
  `override/` resolution and game identity detection (BG1/BG2/IWD/PST and the Enhanced Editions,
  including SoD/EET/BGT refinement). Read-only and streamed. A `chitin.key` naming a BIF outside the
  game folder is refused.
- Effect opcode reference: `opcodeReading(opcode, engine)` and `OpcodeReadings` carry one entry per
  engine reading of each opcode number - every Enhanced Edition and Icewind Dale 2 opcode included -
  with names, parameter labels, enum tables, and per-engine availability.
- `BinaryParser` declares its game `family` (`fallout` / `infinity-engine`), and `getByExtension`
  takes an optional family, so an extension both engines claim (`.pro`) resolves to the right parser.
- `fgbin --jobs <n>` processes directory files with `n` parallel workers. Output order matches the
  sequential walk; with `--check`, all files are checked before the exit code instead of stopping at
  the first mismatch.

### Fixed

- Signed fields no longer read as huge positive numbers: an effect's Save Bonus, an item ability's
  Damage and THAC0 bonuses, a creature's THAC0, and Fallout ammo's AC and DR modifiers now parse and
  serialise as the signed values the engines store. JSON snapshots of affected records change
  accordingly.

## 0.4.0

### Added

- `getNumericTypeRange`, `getDomainRange`, and the `NumericRange` type: a scalar field's valid numeric range, derived from its integer type and any domain constraint.
- Field presentation entries can now carry optional `description` and `docUrl` (a field's IESDP documentation text and doc link), for editor tooltips. Presentation-only - never part of the parsed record or the JSON snapshot.

## 0.3.0

### Changed

- Oversized JSON snapshots (crafted to inflate array lengths) are now rejected before allocation.
- Registering two parsers or format adapters under the same id now throws instead of silently overwriting.
- Proto-dir `.pro` reads (MAP subtype resolution) are now capped at the PRO size budget.

### Removed

- `findEditableField` is no longer exported; there is no replacement.

### Fixed

- Trailing-NUL trimming no longer leaves a literal NUL byte at the end of a trimmed value.
- CRE: an empty section whose offset a shrinking edit pushed past end-of-file is now recomputed correctly on save.
- The CLI's JSON-snapshot input-size cap can no longer be raced past by swapping the file mid-read.

## 0.2.0

### Added

- `fgbin --proto-dir <dir>`: load MAP object-subtype proto overrides from an explicit directory instead of the default sibling `<mapDir>/../proto/`. MAP inputs only; exits non-zero if the directory is missing.
- Structure-editing operations for in-place record mutation: add / remove / duplicate for MAP objects and variables and for ITM / SPL / CRE abilities and effects, with opaque-range re-anchoring for byte-faithful round-trips.

### Changed

- `fgbin` enforces a per-format input-size cap on CRE files, matching the other formats.

### Fixed

- PRO drug-effect fields are decoded as signed int32 (negative values were previously misread).
- CRE proficiencies are decoded as separate active and original-class values.
- MAP parsing clamps an out-of-range script-section count to the remaining buffer instead of overrunning it.

## 0.1.0

Initial release.
