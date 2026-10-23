//! Harness for the Rust ITM codec over a directory of files.
//!
//! `fgbin itm roundtrip <dir> <report.json>`: decodes and encodes every `.itm` under `<dir>` and writes, per file
//! (keyed by its path relative to `<dir>`), whether the output is identical to the input, where it first differs, or
//! why it was refused, with the output's sha256 for comparison against another implementation.
//!
//! `fgbin itm decode-only <dir>`: decodes every `.itm` under `<dir>` and prints how many decoded, for timing.
//!
//! `fgbin itm decode <file>`: prints the decoded document as JSON, the same text the wasm module returns.

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use formats_ie::itm::decode;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["itm", "roundtrip", dir, report] => roundtrip(Path::new(dir), Path::new(report)),
        ["itm", "decode-only", dir] => decode_only(Path::new(dir)),
        ["itm", "decode", file] => decode_to_json(Path::new(file)),
        _ => Err(
            "usage: fgbin itm roundtrip <dir> <report.json> | fgbin itm decode-only <dir> | fgbin itm decode <file>"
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

fn roundtrip(dir: &Path, report: &Path) -> Result<(), String> {
    let mut entries = Map::new();
    for file in itm_files(dir)? {
        let input = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        let key = file
            .strip_prefix(dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        entries.insert(key, roundtrip_one(&input));
    }
    let count = entries.len();
    let text = serde_json::to_string_pretty(&Value::Object(entries)).map_err(|error| error.to_string())?;
    fs::write(report, text).map_err(|error| format!("{}: {error}", report.display()))?;
    println!("{count} files, report {}", report.display());
    Ok(())
}

fn roundtrip_one(input: &[u8]) -> Value {
    let (doc, diagnostics) = match decode(input) {
        Ok(decoded) => decoded,
        Err(refused) => return json!({ "verdict": "refused", "reason": refused.to_string() }),
    };
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    match doc.encode() {
        Err(diagnostic) => json!({ "verdict": "unencodable", "codes": codes, "reason": diagnostic.to_string() }),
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

fn decode_only(dir: &Path) -> Result<(), String> {
    let (mut decoded, mut refused) = (0_usize, 0_usize);
    for file in itm_files(dir)? {
        let input = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        if decode(&input).is_ok() {
            decoded += 1;
        } else {
            refused += 1;
        }
    }
    println!("{decoded} decoded, {refused} refused");
    Ok(())
}

/// Every `.itm` file under `dir`, any case, sorted so reports are stable.
fn itm_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let listing = fs::read_dir(&current).map_err(|error| format!("{}: {error}", current.display()))?;
        for entry in listing {
            let path = entry.map_err(|error| format!("{}: {error}", current.display()))?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("itm")) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}
