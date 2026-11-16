# Native fgtp

Transpile TD to WeiDU D and TBAF to BAF through `transform-core` without Node, a game installation or WeiDU.

Build with `cargo build --release -p fgtp-cli`. Run `target/release/fgtp --help` for options.
By default generated text goes to stdout. `--save` writes beside each source; `--check` detects missing or stale
outputs without writing. `-r` scans directories, `-q` suppresses counts, and `--jobs` bounds parallel transforms.
Warnings and errors go to stderr. Success exits 0; a stale check or any failure exits 1.

The native command checks TD/TBAF rules only, without the full TypeScript type check.
The npm `fgtp` command retains that check by default. `--no-typecheck` is accepted by the native command
for compatibility; core language checks always run.

The filesystem host resolves imports and supplies immutable source snapshots. The core parses, links,
evaluates and emits bytes. Output writes stay in the command. Both output streams handle closed pipes,
and a closed reporting stream does not stop a recursive save.
