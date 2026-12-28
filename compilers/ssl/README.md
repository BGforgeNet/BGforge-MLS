# @bgforge/ssl

Fallout SSL compiler: preprocessor, parser, optimizer and INT back end, plus the `ssl` command-line
front end, as well as INT decompiler. It is a library rather than a program: no binary to install, and
no process to start, which is what lets the extension compile in places neither of the other two can be
run.

The extension's language server uses it as a library; the CLI exists so the same compiler can be driven from
a build script or checked by hand.

## Install

```bash
pnpm add -g @bgforge/ssl
```

Requires Node 22 or newer.

## Output

Compiled output is byte-identical to the reference `sslc` compiler at optimization levels 0, 1 and 2,
across every script in the Fallout modding corpora this repository tests against. The `.int` a script
compiles to here is the one it would have compiled to there, so an existing build can adopt this compiler
without reissuing anything it has already shipped.

## CLI

```bash
ssl script.ssl                 # installed
pnpm build:ssl                 # from a clone: produces compilers/ssl/out/cli.js
pnpm ssl script.ssl            # from a clone, or: node compilers/ssl/out/cli.js
```

The switches are the reference compiler's, so a build script written for it can call this instead:

```
Usage: ssl {switches} filename [-o outputname] [filename [..]]
  -q    accepted and ignored (this compiler never waits for input)
  -n    no warnings
  -b    not supported: backward compatibility mode
  -l    no logo
  -p    accepted and ignored (this compiler always preprocesses)
  -P    preprocess only (don't generate .int)
  -F    accepted and ignored (this compiler emits no #line directives)
  -w    accepted and ignored (no effect in the reference either)
  -O<level>  optimize code
             0 - none
             1 - only remove unreferenced variables/procedures (default)
             2 - full (same as -O)
             3 - honoured as 2
  -d    show debug info
  -s    enable short-circuit evaluation for boolean operators (AND, OR)
  -D    dump the program as source after optimizations
  -j<n> compile n inputs at once (default: one per core; -j1 to disable)
  -m<macro>[=<val>]  define a macro named "macro" for conditional compilation
  -I<path>  specify an additional directory to search for include files
  -x, --decompile  read a compiled script and write its source (.int -> .ssl)
  -X, --listing    read a compiled script and write its instruction listing (.int -> .lst)
  --check  run the checks only: no optimization, no .int written
  --fail-on=<check>[,<check>]  fail an input on these checks' findings (no-reply, lost-option; all: any warning)
  -h, --help  show this help
```

Switches are read only up to the first file name, and everything after it is an input file optionally
followed by `-o <path>` - the reference's own grammar. `ssl -O2 a.ssl -o a.int b.ssl` compiles both;
`ssl a.ssl -O2` compiles `a.ssl` and then looks for a file called `-O2`.

Several inputs are compiled in parallel, one worker per core. Each is its own translation unit, reading
only its own source and the headers it includes, so nothing is shared between them and the outputs do not
depend on the schedule; output is buffered per input and printed in input order, so a parallel run reads
exactly like a sequential one. Over the Restoration Project corpus at `-O2` this scales close to linearly
with the cores given to it. Pass `-j1` where a build system already parallelises, or `-j<n>` to cap it.

### Where it differs from the reference

Everything below is a deliberate difference, not a gap:

| Switch or behaviour         | Difference                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `-b`                        | Refused. It removes later keywords - `switch`, `for`, `foreach`, `break`, `continue`, `pure`, `inline`, `tokenize` - from the language so old scripts may use them as names. This compiler's grammar has no mode that can express that.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `-O3`                       | Honoured as `-O2`, with a warning. The passes above level 2 rename identifiers and share variable slots, both of which the reference's own source marks as known to break code.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `-p`                        | Ignored: this compiler always preprocesses. The reference runs mcpp only when asked, so without `-p` its `-m` and `-I` reach nothing and no directive is acted on at all - a `#ifdef` compiles both arms and a `#define` is discarded rather than expanded. Its lexer reads only `#line` and `#pragma sce`; every other directive line it skips.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `-F`                        | Ignored: this compiler's preprocessor emits no `#line` directives, so there are no paths in them to lengthen. `-P` output therefore carries no line markers.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `-q`                        | Ignored: this compiler never waits for input.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Warnings                    | Three of the reference's, chosen for being about the script rather than about the compiler: an unknown escape in a string, a declaration repeated where the first one wins, and a script with no `start` or other procedure the engine calls - the reference warns on a missing `start` alone, which a script entered only through a handler such as `spatial_p_proc` has no use for. Its other four are not reproduced - `Procedure X not referenced` fires on timed and conditional procedures, which the engine calls without any reference existing, and the remaining three report what its optimiser could not do. `-n` suppresses them, as it does there. The named checks (see Checks below) are this compiler's own; the reference has none.                                                                               |
| Error reporting             | Every error a phase finds is reported, so one attempt names all of them; the phases run in order and the first one with any stops the compile, since later phases would only report damage the earlier errors caused. The reference does this in its preprocessor alone - its compiler proper stops at the first error.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Error positions             | Every error carries the line and column it happened at. The reference's code-generation errors carry none - a procedure declared and never defined is reported as `<none>:-1`, naming the procedure but nothing to navigate to. An editor turns the position into the diagnostic's location, so a missing one puts the squiggle on line 1.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Copy then modify at `-O2`   | `a = c; a += b;` keeps the value it was given: the copy folds into `a := c + b`. The reference drops the copy at `-O2` and reads the destination rather than the source, emitting `a := a + b` - so the sum is taken from the slot the copy was supposed to fill, which nothing has written. It emits the correct sequence at `-O0` and `-O1`, where the two agree byte for byte. Parity at `-O2` is therefore unreachable for a script that does this without reproducing the fault.                                                                                                                                                                                                                                                                                                                                               |
| Procedure named by a string | At `-O1` and `-O2`, `call "foo"` counts as a reference to `foo`, so the procedure is kept. The reference drops a procedure no identifier names, so its compiled script asks the engine to look up a name that is no longer in the procedure table, which the engine treats as a fatal script error. The two agree at `-O0`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Timed delay                 | `procedure p in <expr>` requires an integer. The engine reads that table field raw and compares it as an unsigned deadline against the current game time, so a string's offset lands there as a small number that has already passed, and the procedure fires at once instead of after a delay. The reference emits one anyway.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Procedure as a variable     | Writing to a procedure's name - `p := 1`, `p++`, or a `for`/`foreach` loop variable naming one - is refused. The reference resolves the name to a number that is not a variable slot and stores into the local frame at that offset, which the frame does not reach: the engine indexes its value stack there, so the write either lands past the end or overwrites a live value belonging to something else. No corpus script does this.                                                                                                                                                                                                                                                                                                                                                                                           |
| Engine function as a value  | An engine function documented to return nothing is refused where a value is expected: `x := reg_anim_destroy(o)`. The engine pushes no result for it, so the assignment takes whatever the stack held. The reference refuses most such functions the same way, but accepts some sfall ones as values: the `reg_anim_` family, `register_hook_proc`, `register_hook_proc_spec`, `save_array` and `selectfilelist`.                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Exported, never defined     | `export procedure p;` with no definition is refused, as any procedure declared and never defined is. The reference compiles it with no code, so its table entry points at the code of whatever procedure comes next.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `-m`                        | May be repeated, each defining a macro; the reference keeps only the last. A macro that takes parameters is refused rather than silently mis-defined.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Missing input               | An error that exits non-zero. The reference warns and still exits 0, which lets a build succeed without having read its input.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Output naming               | The extension is read off the file name, not the whole path, so a directory containing a dot no longer misnames the output. A source already called `.int` compiles to `<name>1.int` rather than losing a character.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Globs                       | Not expanded: arguments are taken literally and glob expansion is left to the shell. The reference expands them itself, for Windows.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `-x`, `-X`                  | Read a compiled script instead of writing one: `-x` recovers it as source, `-X` as an instruction listing. The reference cannot read an `.int` at all. `-x` refuses a file it cannot structure back into source, where `-X` still describes one - which is what makes the listing worth its own switch rather than a fallback. Without `-o`, `-x` refuses to write over a `.ssl` already beside the compiled script, which is usually the source it was compiled from. Neither accepts the switches that shape a compile (`-O`, `-I`, `-m`, `-s`, `-P`, `-D`): those are refused rather than ignored, so nobody reads `-O2` as having optimised a decompile. Names not stored in a compiled script - locals, arguments, constants, macros and comments - cannot be recovered, and the recovered source says so in a header comment. |
| `--check`, `--fail-on`      | Run the named checks (see Checks below), which the reference does not have: `--check` stops before the optimiser and writes no output; `--fail-on` makes a finding of the checks it names, or with `all` any warning, an error.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| No-op switches              | `-q`, `-p`, `-F` and `-w` are accepted for compatibility and each says once that it did nothing. `-n` silences those notes along with warnings, for a build script that cannot drop the switch. The reference is silent about all four.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Several inputs              | Compiled in parallel, and one that fails does not stop the others: every input is attempted and the count of failures is reported at the end. The reference abandons the rest of the batch at its first error - given three files whose first is broken it writes no output at all, including for the two that compile.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `-j<n>`                     | Not a reference switch. It sets how many inputs are compiled at once and changes nothing about the output; the reference compiles one at a time.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `-h`, `--help`              | Prints the usage. The reference has no help switch and silently ignores `--help`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Engine limits               | A script past an engine limit is refused where [the table below](#engine-limits) says so. The reference compiles it, and the script then fails in the game.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |

Matching the reference byte for byte is not itself a requirement - the standing rule is that every deliberate
difference is understood and recorded in the table above. Two conventions go with that: the reference's own
tables are not vendored (a handful of values in a test is fine), and its source files and internal symbols are
never cited - describe what it does instead.

### Engine limits

What a compiled script must stay inside to run. The engine column is the original Fallout 2 executable, which sfall
leaves as it is in each of these; the fallout2-ce column gives that port's own value. Both front ends, SSL and
TSSL, check the same limits.

| Limit                                                          | Engine                                                                                                                                                                                                           | fallout2-ce | This compiler                                                                                                                                                                                                                                   |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Value stack                                                    | 682 values: 4096 bytes of 6-byte values. A push past it stops the script with a fatal error                                                                                                                      | 4097 values | Refuses a procedure whose arguments and locals, with the script's globals, need more than 682. That is a floor: a caller's frame and the temporaries of an expression are on the stack too, so a script under it can still overflow at run time |
| Return stack                                                   | 4096 bytes. Each script call keeps two entries on it until it returns                                                                                                                                            | 4097 values | Not checked: how deep calls nest is decided at run time                                                                                                                                                                                         |
| Exported and imported names                                    | 31 characters are kept, and a lookup compares them with the full name, so a longer one is never found. An exported variable stops its script at load with a fatal error; importers of a procedure do not find it | Same        | Refused past 31 characters                                                                                                                                                                                                                      |
| Exported variables and procedures, all loaded scripts together | 1013 of each                                                                                                                                                                                                     | Same        | Not checked: no one script reaches it                                                                                                                                                                                                           |
| Integer literal                                                | One 32-bit operand                                                                                                                                                                                               | Same        | Refused past 32 bits, at the literal. Up to `0xFFFFFFFF` (4294967295) is accepted, read as its 32-bit pattern                                                                                                                                   |
| String in the string table                                     | Read up to its NUL, with no limit of its own                                                                                                                                                                     | Same        | Refused past 65533 bytes, where the record's 16-bit length wraps. The engine would still read it, but anything walking the table by those lengths would not, this compiler's `-x` included                                                      |
| String built at run time                                       | 32766 bytes; a longer one is cut short without an error                                                                                                                                                          | Same        | Not checked: the length is known only at run time                                                                                                                                                                                               |
| Instructions per turn                                          | A script runs a fixed number of instructions before the next one gets a turn; `critical` lifts that until the procedure returns                                                                                  | 10 per turn | Not a limit on the script; a `critical` procedure that never returns hangs the game                                                                                                                                                             |

## Checks

Beside the reference's warnings, the compiler runs named checks for defects a script compiles with but
misbehaves from in game. Each warning ends in the check's name in brackets. `-n` turns them off with the rest.

| Check         | Finds                                                                                                                                                                                                  |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `no-reply`    | A dialog option on a path that sets no reply. The engine keeps the previous reply and runs the chosen option in that reply's script - in the first node of a conversation, possibly another critter's. |
| `lost-option` | A dialog option added before a reply on the same path. Setting a reply clears the options added so far.                                                                                                |

`no-reply` leaves alone three shapes scripts use on purpose: an `else if` chain whose every arm sets a reply
and that has no final `else`; options after `gdialog_mod_barter`, which returns to the reply that led to it;
and a node that only options lead to and that never sets a reply, which continues the previous one.

A comment silences one check at one line:

```
NOption(263, Node049a, 004); // bgforge-ignore no-reply re-entry keeps reply 265 on purpose

// bgforge-ignore no-reply,lost-option -- kept for the restored quest
NOption(200, Node022, 004);
```

The comment applies to its own line when code shares it, and to the next line otherwise; a finding in a
header is silenced in the header. Several checks are joined by commas without spaces. A reason is required,
and `--` before it is optional. A directive missing its check or its reason, naming an unknown check, or - in
the script being compiled - silencing nothing at its line is itself a warning. A header's directive is not
called unused, since whether it silences anything depends on the script that includes the header.

To gate a build on the checks without replacing its compiler, run them as a step of their own:
`ssl -l --check --fail-on=all <scripts>` preprocesses, parses and lowers each script, writes nothing, prints
each warning as an error and exits 1 when there was one. `--fail-on=no-reply,lost-option` fails on those
checks only and leaves the other warnings warnings. A finding a `bgforge-ignore` comment silences does not
fail the run.

## The two oracle manifests, and why they pin opposite things

Both sweeps compare against committed digests rather than a live process, and the difference between what
they pin is the whole point of having two.

| Manifest                                 | Sweep                                 | Pins                                  | Regenerated by                      |
| ---------------------------------------- | ------------------------------------- | ------------------------------------- | ----------------------------------- |
| `test/integration/reference-oracles.txt` | each pinned corpus script, each level | the corpus AND the reference compiler | `pnpm ssl-oracles`                  |
| `test/integration/tssl-int-oracles.txt`  | each `.tssl` in a mod repo            | the corpus only                       | `pnpm tssl-oracles <repo> --update` |

`reference-oracles.txt` pins the compiler because bumping it invalidates the oracle: the digests describe
what that version emits. `pnpm ssl-oracles` re-runs the bundled compiler over the whole corpus and refuses to
write a manifest ours diverges from. The sweeps assert the corpus and compiler pins themselves and fail with
"regenerate" once either has moved.

A mod's `.ssl` generated from its `.tssl` has no entry. Its text moves with the TSSL compiler, which no pin
covers, so the sweeps run the reference compiler on it live. `scripts/generate-external-ssl.sh` writes those
files, as the mod's own build does, and `pnpm test` runs it before the sweeps.

`tssl-int-oracles.txt` is the inverse. There both the transpiler and the compiler are ours and under test, so
a digest that moves is a finding to review, never a prompt to regenerate - only the corpus is pinned, and
`--update` is an explicit reviewed act. Unlike `ssl-equiv`, it needs no committed `.ssl` to compare
against, so it holds for a mod that does not commit the intermediate. It is also the only sweep that
compiles a real script with `-s`; the switch sets are recorded in the manifest header and include the
`-O2 -s` mods actually ship.

## Library

```ts
import { compileFile, preprocess, readInt } from "@bgforge/ssl";
```

`compileFile` and `compileText` take a `web-tree-sitter` parser the caller owns, because loading the
grammar is asynchronous and every caller already has one. `buildProgram` and `emitProgram` are the same
pipeline split at the point where the optimized program exists, for callers that want to inspect it.
`readInt`, `formatDisassembly` and `decompileToProgram` read compiled files back, and `printProgram`
renders a recovered program as source. To compile that source back over the file it came from, pass the
original program's `stringLiterals` through `preserveStringOrder` into the rebuilt one before emitting:
a string's table position follows the order the source mentions it, so without that the bytes shift
even where the text did not change.
