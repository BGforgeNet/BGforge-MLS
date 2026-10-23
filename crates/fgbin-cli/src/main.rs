//! Harness for the Rust ITM codec over a directory of files.
//!
//! `fgbin itm roundtrip <dir> <report.json>`: decodes and encodes every `.itm` under `<dir>` and writes, per file
//! (keyed by its path relative to `<dir>`), whether the output is identical to the input, where it first differs, or
//! why it was refused, with the output's sha256 for comparison against another implementation.
//!
//! `fgbin itm decode-only <dir>`: decodes every `.itm` under `<dir>` and prints how many decoded, for timing.
//!
//! `fgbin itm decode <file>`: prints the decoded document as JSON, the same text the wasm module returns.
//!
//! `fgbin itm validate <dir> <report.json>`: writes every file's `validate` findings (severity, code, path), or why
//! decode refused it.
//!
//! `fgbin itm decode-encode <dir>`: decodes and encodes every `.itm` under `<dir>` with no report, for timing against
//! a TypeScript parse plus serialize. `fgbin itm decode-json <dir>`: decodes and renders every document as JSON,
//! reading every field. The timing commands read all files first and print the codec's own time as `inProcessMs`.
//!
//! `fgbin archive list|hash`: the install's resource namespace; see the `archive` module.
//!
//! `fgbin scripts parity <dir>`: DLG and BCS against the TypeScript codecs; see the `scripts` module.
//! `fgbin scripts compile <ids dir> <in.baf> <out.bcs>`: one BAF through the Rust compiler.
//!
//! `fgbin script inventory <file>...`: the constructs mod scripts use; see the `script` module.

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

mod archive;
mod script;
mod scripts;

use formats_ie::diagnostic::Severity;
use formats_ie::itm::decode;
use formats_ie::{are, cre, sto};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["itm", "roundtrip", dir, report] => roundtrip(Path::new(dir), Path::new(report), "itm", itm_coded),
        ["cre", "roundtrip", dir, report] => roundtrip(Path::new(dir), Path::new(report), "cre", cre_coded),
        ["cre", "encode", input, output] => cre_encode(Path::new(input), Path::new(output)),
        ["are", "roundtrip", dir, report] => roundtrip(Path::new(dir), Path::new(report), "are", are_coded),
        ["sto", "roundtrip", dir, report] => roundtrip(Path::new(dir), Path::new(report), "sto", sto_coded),
        ["are", "remove-matching", dir, resref, out] => remove_matching(Path::new(dir), resref, Path::new(out), "are"),
        ["sto", "remove-matching", dir, resref, out] => remove_matching(Path::new(dir), resref, Path::new(out), "sto"),
        ["itm", "decode-only", dir] => decode_only(Path::new(dir)),
        ["itm", "decode", file] => decode_to_json(Path::new(file)),
        ["itm", "decode-encode", dir] => decode_encode(Path::new(dir)),
        ["itm", "decode-json", dir] => decode_json(Path::new(dir)),
        ["itm", "validate", dir, report] => validate(Path::new(dir), Path::new(report)),
        ["archive", "list", game, out] => archive::list(Path::new(game), Path::new(out)),
        ["archive", "hash", game, ext, out] => archive::hash(Path::new(game), ext, Path::new(out)),
        ["key", "encode", input, out] => archive::key_encode(Path::new(input), Path::new(out)),
        ["script", "inventory", files @ ..] if !files.is_empty() => script::list(files),
        ["scripts", "parity", dir] => scripts::parity(Path::new(dir)),
        ["scripts", "compile", ids, input, output] => {
            scripts::compile(Path::new(ids), Path::new(input), Path::new(output))
        }
        ["tlk", "append", input, out, texts @ ..] => {
            let texts: Vec<String> = texts.iter().map(|t| (*t).to_owned()).collect();
            archive::tlk_append(Path::new(input), Path::new(out), &texts)
        }
        _ => Err(
            "usage: fgbin itm roundtrip <dir> <report.json> | fgbin itm decode-only <dir> | fgbin itm decode <file> \
             | fgbin archive list <game> <out.tsv> | fgbin archive hash <game> <ext> <out.tsv>"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fgbin: {message}");
            ExitCode::FAILURE
        }
    }
}

fn decode_to_json(file: &Path) -> Result<(), String> {
    let input = fs::read(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let (doc, diagnostics) = decode(&input).map_err(|refused| format!("{}: {refused}", file.display()))?;
    println!("{}", doc.to_json(&diagnostics));
    Ok(())
}

fn validate(dir: &Path, report: &Path) -> Result<(), String> {
    let mut entries = Map::new();
    for file in itm_files(dir)? {
        let input = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let key = file
            .strip_prefix(dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let entry = match decode(&input) {
            Err(refused) => json!({ "refused": refused.to_string() }),
            Ok((doc, _)) => {
                let findings: Vec<Value> = doc
                    .validate()
                    .iter()
                    .map(|d| {
                        let severity = match d.severity {
                            Severity::Error => "error",
                            Severity::Warning => "warning",
                        };
                        let path = d.path.map(|p| p.to_string());
                        json!({ "severity": severity, "code": d.code.as_str(), "path": path })
                    })
                    .collect();
                json!({ "findings": findings })
            }
        };
        entries.insert(key, entry);
    }
    let count = entries.len();
    let text = serde_json::to_string_pretty(&Value::Object(entries)).map_err(|error| error.to_string())?;
    fs::write(report, text).map_err(|error| format!("{}: {error}", report.display()))?;
    println!("{count} files, report {}", report.display());
    Ok(())
}

/// One file's decode and encode: the refusal, or the decode findings' codes and the encode result.
type Coded = Result<(Vec<&'static str>, Result<Vec<u8>, String>), String>;

fn itm_coded(input: &[u8]) -> Coded {
    let (doc, diagnostics) = decode(input).map_err(|refused| refused.to_string())?;
    let codes = diagnostics.iter().map(|d| d.code.as_str()).collect();
    Ok((codes, doc.encode().map_err(|d| d.to_string())))
}

fn cre_coded(input: &[u8]) -> Coded {
    let (doc, diagnostics) = cre::decode(input).map_err(|refused| refused.to_string())?;
    let codes = diagnostics.iter().map(|d| d.code.as_str()).collect();
    Ok((codes, doc.encode().map_err(|d| d.to_string())))
}

fn are_coded(input: &[u8]) -> Coded {
    let (doc, diagnostics) = are::decode(input).map_err(|refused| refused.to_string())?;
    let codes = diagnostics.iter().map(|d| d.code.as_str()).collect();
    Ok((codes, Ok(doc.encode())))
}

fn sto_coded(input: &[u8]) -> Coded {
    let (doc, diagnostics) = sto::decode(input).map_err(|refused| refused.to_string())?;
    let codes = diagnostics.iter().map(|d| d.code.as_str()).collect();
    Ok((codes, Ok(doc.encode())))
}

/// The item resref of record `index`, upper-cased, from a field read.
fn resref_of(value: Result<are::Value, formats_ie::diagnostic::Diagnostic>) -> Result<String, String> {
    match value.map_err(|d| d.to_string())? {
        are::Value::Chars(bytes) => Ok(String::from_utf8_lossy(&bytes).to_uppercase()),
        other @ (are::Value::Int(_) | are::Value::Ints(_)) => Err(format!("an item resref read as {other:?}")),
    }
}

/// Removes every item named `resref` the way WeiDU's removal macros select them (an area: the items its containers
/// hold; a store: its items for sale) from each file under `dir`, writing the files that changed to `out`.
fn remove_matching(dir: &Path, resref: &str, out: &Path, ext: &str) -> Result<(), String> {
    let wanted = resref.to_uppercase();
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut written = 0;
    for file in files(dir, ext)? {
        let input = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let output = match ext {
            "are" => {
                let (mut doc, _) = are::decode(&input).map_err(|r| format!("{}: {r}", file.display()))?;
                let mut matched = Vec::new();
                for c in 0..doc.container_count().unwrap_or(0) {
                    let (first, count) = doc.container_items(c).map_err(|d| d.to_string())?;
                    for i in first..first + count {
                        if resref_of(doc.get(are::Place::Item(i), "item"))? == wanted {
                            matched.push(i);
                        }
                    }
                }
                matched.sort_unstable();
                matched.dedup();
                for i in matched.into_iter().rev() {
                    doc.remove_item(i).map_err(|d| d.to_string())?;
                }
                doc.encode()
            }
            _ => {
                let (mut doc, _) = sto::decode(&input).map_err(|r| format!("{}: {r}", file.display()))?;
                for i in (0..doc.item_count().unwrap_or(0)).rev() {
                    if resref_of(doc.get(sto::Place::Item(i), "name"))? == wanted {
                        doc.remove_item(i).map_err(|d| d.to_string())?;
                    }
                }
                doc.encode()
            }
        };
        if output != input {
            let name = file.file_name().ok_or("a file without a name")?;
            fs::write(out.join(name), output).map_err(|e| format!("{}: {e}", out.display()))?;
            written += 1;
        }
    }
    println!("{written} files changed");
    Ok(())
}

/// Decodes one creature and writes its canonical encoding, for a byte-level look at one file.
fn cre_encode(input: &Path, output: &Path) -> Result<(), String> {
    let bytes = fs::read(input).map_err(|error| format!("{}: {error}", input.display()))?;
    let (_, encoded) = cre_coded(&bytes)?;
    fs::write(output, encoded?).map_err(|error| format!("{}: {error}", output.display()))
}

fn roundtrip(dir: &Path, report: &Path, ext: &str, coded: fn(&[u8]) -> Coded) -> Result<(), String> {
    let mut entries = Map::new();
    for file in files(dir, ext)? {
        let input = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let key = file
            .strip_prefix(dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        entries.insert(key, roundtrip_one(&input, coded(&input)));
    }
    let count = entries.len();
    let text = serde_json::to_string_pretty(&Value::Object(entries)).map_err(|error| error.to_string())?;
    fs::write(report, text).map_err(|error| format!("{}: {error}", report.display()))?;
    println!("{count} files, report {}", report.display());
    Ok(())
}

fn roundtrip_one(input: &[u8], coded: Coded) -> Value {
    let (codes, encoded) = match coded {
        Ok(decoded) => decoded,
        Err(reason) => return json!({ "verdict": "refused", "reason": reason }),
    };
    match encoded {
        Err(reason) => json!({ "verdict": "unencodable", "codes": codes, "reason": reason }),
        Ok(output) => {
            let sha256: String = Sha256::digest(&output)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if output == input {
                json!({ "verdict": "identical", "sha256": sha256, "codes": codes })
            } else {
                let first_diff = input
                    .iter()
                    .zip(&output)
                    .position(|(a, b)| a != b)
                    .unwrap_or(input.len().min(output.len()));
                json!({ "verdict": "differs", "sha256": sha256, "firstDiff": first_diff, "codes": codes })
            }
        }
    }
}

/// Every file's bytes, read before any timing starts: the in-process figure is the codec's alone.
fn read_all(dir: &Path) -> Result<Vec<Vec<u8>>, String> {
    itm_files(dir)?
        .iter()
        .map(|file| fs::read(file).map_err(|error| format!("{}: {error}", file.display())))
        .collect()
}

fn decode_only(dir: &Path) -> Result<(), String> {
    let inputs = read_all(dir)?;
    let start = Instant::now();
    let decoded = inputs.iter().filter(|input| decode(input).is_ok()).count();
    let elapsed = start.elapsed();
    println!(
        "{decoded} decoded, {} refused, inProcessMs={:.1}",
        inputs.len() - decoded,
        elapsed.as_secs_f64() * 1000.0
    );
    Ok(())
}

/// Decode plus reading every field into JSON text: the work a parse that materializes every value does, which a bare
/// decode (layout only, fields read on access) does not.
fn decode_json(dir: &Path) -> Result<(), String> {
    let inputs = read_all(dir)?;
    let start = Instant::now();
    let (mut decoded, mut chars) = (0_usize, 0_usize);
    for input in &inputs {
        if let Ok((doc, diagnostics)) = decode(input) {
            decoded += 1;
            chars += doc.to_json(&diagnostics).len();
        }
    }
    let elapsed = start.elapsed();
    println!(
        "{decoded} decoded ({chars} JSON characters), {} refused, inProcessMs={:.1}",
        inputs.len() - decoded,
        elapsed.as_secs_f64() * 1000.0
    );
    Ok(())
}

fn decode_encode(dir: &Path) -> Result<(), String> {
    let inputs = read_all(dir)?;
    let start = Instant::now();
    let (mut encoded, mut bytes) = (0_usize, 0_usize);
    for input in &inputs {
        if let Ok(Ok(output)) = decode(input).map(|(doc, _)| doc.encode()) {
            encoded += 1;
            bytes += output.len();
        }
    }
    let elapsed = start.elapsed();
    // The byte total keeps the encoder's output observable, so no build can drop the work being timed.
    println!(
        "{encoded} encoded ({bytes} bytes), {} refused or unencodable, inProcessMs={:.1}",
        inputs.len() - encoded,
        elapsed.as_secs_f64() * 1000.0
    );
    Ok(())
}

/// Every `.itm` file under `dir`, any case, sorted so reports are stable.
fn itm_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    files(dir, "itm")
}

/// Every file with extension `ext` under `dir`, any case, sorted so reports are stable.
fn files(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let listing = fs::read_dir(&current).map_err(|error| format!("{}: {error}", current.display()))?;
        for entry in listing {
            let path = entry.map_err(|error| format!("{}: {error}", current.display()))?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|found| found.eq_ignore_ascii_case(ext)) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}
