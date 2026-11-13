#[path = "support/tra_installer.rs"]
mod oracle;

use formats_ie::tra::installer;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

fn current(text: &str) -> Result<Vec<(i64, String)>, String> {
    let mut result: Vec<(i64, String)> = Vec::new();
    for entry in installer::read(text, true).map_err(|error| error.to_string())? {
        let key = entry.key.parse::<i64>().map_err(|e| e.to_string())?;
        match result.iter_mut().find(|(number, _)| *number == key) {
            Some((_, value)) => *value = entry.text,
            None => result.push((key, entry.text)),
        }
    }
    Ok(result)
}

#[test]
fn retains_native_installer_policy() {
    for text in [
        "",
        "@1 = ~a~ [S] ~b~ [F]\n",
        "@1 = ~~~~~a ~ b~~~~~\n",
        "@1 = ~a~\n@01 = ~b~\n",
        "/* x /* y */ z */ @1 = ~x~",
        "@1 = bare\n",
        "@1 = ~a~ ^ ~b~\n",
        "@1 = ~a~ [S\nND]\n",
        "@1 = ~a~ [open",
        "@-0 = ~a~\n",
        "@999999999999999999999999 = ~x~",
        "@1 = ~a\u{1f600}~\n@2 x",
        "@1 = %open",
    ] {
        assert_eq!(current(text), oracle::read_tra(text), "{text:?}");
    }
}

fn files(root: &Path, seen: &mut HashSet<PathBuf>, output: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !seen.insert(root.canonicalize()?) {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, seen, output)?;
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tra")) {
            output.push(path);
        }
    }
    Ok(())
}

#[test]
fn compares_native_installer_on_all_local_files() -> Result<(), Box<dyn std::error::Error>> {
    let (external, installed) = match (
        std::env::var_os("BGFORGE_TRA_EXTERNAL"),
        std::env::var_os("BGFORGE_TRA_CORPUS"),
    ) {
        (Some(external), Some(installed)) => (external, installed),
        (None, None) => {
            eprintln!("SKIP native TRA corpus: BGFORGE_TRA_EXTERNAL and BGFORGE_TRA_CORPUS are required");
            return Ok(());
        }
        (Some(_), None) | (None, Some(_)) => return Err("Set both BGFORGE_TRA_EXTERNAL and BGFORGE_TRA_CORPUS".into()),
    };
    let mut all = Vec::new();
    files(Path::new(&external), &mut HashSet::new(), &mut all)?;
    assert_eq!(all.len(), 1892);
    files(Path::new(&installed), &mut HashSet::new(), &mut all)?;
    assert_eq!(all.len(), 1907);
    let mut accepted = 0;
    for path in &all {
        let bytes = fs::read(path)?;
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        let old = oracle::read_tra(&text);
        accepted += usize::from(old.is_ok());
        assert_eq!(current(&text), old, "{}", path.display());
    }
    eprintln!(
        "native TRA parity: files={}, accepted={accepted}, one-sided refusals=0",
        all.len()
    );
    Ok(())
}
