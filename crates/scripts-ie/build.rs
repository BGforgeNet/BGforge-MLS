//! Compiles the repo's BAF grammar (the generated `parser.c` and its external scanner) into the crate, so the
//! compiler here and the editor read BAF through one grammar. `pnpm build:grammar` generates the parser.

#[cfg(feature = "baf")]
use std::path::PathBuf;

#[cfg(not(feature = "baf"))]
fn main() {}

#[cfg(feature = "baf")]
fn main() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../grammars/weidu-baf/src");
    let parser = src.join("parser.c");
    let scanner = src.join("scanner.c");
    assert!(
        parser.exists(),
        "{} is absent: run `pnpm build:grammar` first",
        parser.display()
    );
    cc::Build::new()
        .include(&src)
        .file(&parser)
        .file(&scanner)
        .warnings(false)
        .opt_level(3)
        .compile("tree-sitter-baf");
    println!("cargo:rerun-if-changed={}", parser.display());
    println!("cargo:rerun-if-changed={}", scanner.display());
}
