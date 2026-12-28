# Changelog

Notable changes to `@bgforge/ssl` (the compiler library and the `ssl` CLI).

## 0.6.0

- `--fail-on=all` fails an input on any warning, the named checks' findings and the others alike.
- The warning for a script nothing can enter fires only when the script has no `start` and no other procedure
  the engine calls, such as `spatial_p_proc` or `damage_p_proc`; before, it fired on every script without `start`.
  It is reported at the script's first line; before, at the first line of the first header the script included.

## 0.5.0

- `--check` runs the named checks and stops before the optimiser, writing no output: about a sixth faster than
  a full compile, for a build step that only gates on the checks.
- `--fail-on=<check>[,<check>]` makes a finding of the named checks an error, so the input fails and the CLI
  exits 1. A finding a `bgforge-ignore` comment silences does not count.

## 0.4.0

- Warns about a dialog option on a path that sets no reply (`no-reply`), where the engine keeps the previous
  reply and runs the choice in that reply's script, and about an option a later reply clears (`lost-option`).
- A `// bgforge-ignore <check> <reason>` comment silences one check at one line; see the README's Checks.

## 0.3.2

- A macro whose expansion meets a neighbouring token it would join with compiles, as the reference does: under
  `#define N -1`, `a-N` is `a - -1`; before, it was read as `a--1` and refused as a syntax error.

## 0.3.1

- `set_perk_skill1_mag` compiles, to the opcode the reference gives it; before, it was refused as not an engine
  function.

## 0.3.0

- `-O2` folds a hex literal past `0x7FFFFFFF` as its 32-bit pattern, as the reference does: `0xFFFFFFFF == -1`
  folds to 1 and `0xFFFFFFFF / 2` to 0, where they folded to 0 and 2147483647.
- Exports `numberLiteral` and `intLiteralProblem`, the one reading of a numeric literal both front ends use: a `.`
  makes it a float, anything else an integer, refused by name when it does not fit 32 bits.

## 0.2.0

- Compiles `call ... when`, `import` and `export` procedures and blocks, and `export variable` blocks as the
  reference does, and keeps the backslashes of a raw string `@"..."`.
- Drops an unused imported procedure at `-O1` and above.
- Parses the remaining forms the reference accepts: `for` without parentheses, `0X` hex, `5.`, variadic macros,
  an `else` after a macro that opens an `if`. A form it cannot yet emit is refused rather than compiled as a
  plain look-alike.
- A keyword is never read as a name, as in the reference; a macro may still name itself or a parameter like a
  keyword. `in` is no longer an operator.
- A half-typed parameter list, array, map or `begin` is reported as the missing token, not as a syntax error.
- `-x` decompiles `drop_obj`, `gSay_Option`, `gSay_Reply`, `move_obj_inven_to_obj` and `play_sfx` as
  statements: they return nothing.

## 0.1.1

No changes to the library or the CLI; the first version published through npm trusted publishing.

## 0.1.0

First release.

- **Compiles Fallout SSL to INT bytecode** byte-identical to the reference `sslc` at `-O0`, `-O1` and `-O2`,
  across every script in the modding corpora this project tests against. No external compiler is involved.
- **The reference compiler's switches**, so a build script written for `sslc` can call `ssl` instead. The
  deliberate differences are listed in the README.
- **`-x` / `--decompile` and `-X` / `--listing`** read a compiled script back as source or as an
  instruction listing.
- **`-j<n>`** compiles several inputs at once, with output in input order.
- **A library** for the same pipeline: preprocessor, parser, optimiser, INT emitter and decompiler.
