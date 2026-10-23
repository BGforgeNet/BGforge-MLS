//! `fgbin scripts parity <dir>`: the Rust side of the DLG and BCS parity check against the TypeScript codecs, over
//! a directory `scripts/parity/scripts-dump.ts` wrote. Each output is recomputed with `scripts-ie` and compared
//! with the TypeScript one: identical, both refused, different, or refused on one side only. Prints one JSON
//! summary with the first differences; any difference or one-sided refusal fails the run.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use scripts_ie::bcs::{self, BafCompiler, Engine, Symbols};
use scripts_ie::dlg;
use serde_json::json;

#[derive(Default)]
struct Tally {
    counts: BTreeMap<&'static str, usize>,
    examples: Vec<String>,
}

impl Tally {
    fn add(&mut self, verdict: &'static str, detail: impl FnOnce() -> String) {
        *self.counts.entry(verdict).or_default() += 1;
        if matches!(verdict, "different" | "oneSided") && self.examples.len() < 10 {
            self.examples.push(detail());
        }
    }

    fn failed(&self) -> bool {
        self.counts.contains_key("different") || self.counts.contains_key("oneSided")
    }
}

/// Files under `dir` with extension `ext`, sorted.
fn files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    out.sort();
    Ok(out)
}

fn sibling(path: &Path, ext: &str) -> Option<Vec<u8>> {
    fs::read(path.with_extension(ext)).ok()
}

fn name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The first differing byte of two outputs, for the report.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    let at = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    format!("at byte {at} (lengths {} and {})", a.len(), b.len())
}

/// Compares a Rust result with the TypeScript output (`expected`) or refusal (`refused`).
fn judge(tally: &mut Tally, what: &str, ours: Result<Vec<u8>, String>, expected: Option<Vec<u8>>, refused: bool) {
    match (ours, expected) {
        (Ok(ours), Some(theirs)) if ours == theirs => tally.add("identical", String::new),
        (Ok(ours), Some(theirs)) => tally.add("different", || format!("{what}: {}", first_difference(&ours, &theirs))),
        (Err(_), None) if refused => tally.add("bothRefused", String::new),
        (Err(e), Some(_)) => tally.add("oneSided", || format!("{what}: Rust refused, TypeScript did not: {e}")),
        (Ok(_), None) => tally.add("oneSided", || format!("{what}: TypeScript refused, Rust did not")),
        (Err(e), None) => tally.add("oneSided", || {
            format!("{what}: Rust refused ({e}) and TypeScript wrote nothing")
        }),
    }
}

fn compiler(ids: &Path) -> Result<BafCompiler, String> {
    let mut tables = Vec::new();
    for path in files(ids, "ids")? {
        tables.push((
            name(&path),
            fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        ));
    }
    Ok(BafCompiler::new(Symbols::from_tables(tables), Engine::Bg))
}

/// `fgbin scripts compile <ids dir> <in.baf> <out.bcs>`: one source through the Rust compiler, for a look at a
/// difference the parity check reports.
pub fn compile(ids: &Path, input: &Path, output: &Path) -> Result<(), String> {
    let source = fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let bytes = compiler(ids)?.compile(&source)?;
    fs::write(output, bytes).map_err(|e| format!("{}: {e}", output.display()))
}

pub fn parity(dir: &Path) -> Result<(), String> {
    let mut compiler = compiler(&dir.join("ids"))?;

    let mut dlgs = Tally::default();
    for path in files(&dir.join("dlg"), "dlg")? {
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let ours = dlg::read(&bytes).and_then(|d| d.build());
        let refused = path.with_extension("refused").exists();
        judge(&mut dlgs, &name(&path), ours, sibling(&path, "build"), refused);
    }

    let (mut writes, mut decompiles, mut compiles) = (Tally::default(), Tally::default(), Tally::default());
    for path in files(&dir.join("bcs"), "bcs")? {
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let refused = path.with_extension("refused").exists();
        let script = bcs::read(&bytes);
        let what = name(&path);
        judge(
            &mut writes,
            &what,
            script.clone().map(|s| bcs::write(&s)),
            sibling(&path, "write"),
            refused,
        );
        let text = script.map(|s| {
            bcs::decompile(&s, compiler.symbols(), compiler.engine())
                .chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                .collect::<Vec<u8>>()
        });
        judge(&mut decompiles, &what, text, sibling(&path, "baf"), refused);
        // The compile direction over the TypeScript decompiler's text, so the two compilers read the same input.
        if let Some(source) = sibling(&path, "baf") {
            let compile_refused = path.with_extension("compile-refused").exists();
            judge(
                &mut compiles,
                &what,
                compiler.compile(&source),
                sibling(&path, "compiled"),
                compile_refused,
            );
        }
    }

    let mut bafs = Tally::default();
    for path in files(&dir.join("baf"), "baf")? {
        let source = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let what = sibling(&path, "source").map_or_else(|| name(&path), |s| String::from_utf8_lossy(&s).into_owned());
        let refused = path.with_extension("refused").exists();
        judge(
            &mut bafs,
            &what,
            compiler.compile(&source),
            sibling(&path, "compiled"),
            refused,
        );
    }

    let report = |t: &Tally| json!({ "counts": t.counts, "examples": t.examples });
    println!(
        "{}",
        json!({
            "dlgBuild": report(&dlgs),
            "bcsWrite": report(&writes),
            "bcsDecompile": report(&decompiles),
            "bcsCompile": report(&compiles),
            "bafCompile": report(&bafs),
        })
    );
    if [&dlgs, &writes, &decompiles, &compiles, &bafs]
        .iter()
        .any(|t| t.failed())
    {
        return Err("parity failed".to_owned());
    }
    Ok(())
}
