//! Native byte-preserving append against an independent implementation over every localized table.
#[path = "support/tlk_append.rs"]
mod oracle;
use formats_ie::tlk::Tlk;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn walk(dir: &Path, seen: &mut BTreeSet<PathBuf>, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !seen.insert(dir.canonicalize()?) {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let file = entry?.path();
        if file.is_dir() {
            walk(&file, seen, files)?;
        } else if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("tlk")) {
            files.push(file);
        }
    }
    Ok(())
}

#[test]
fn all_localized_tables_preserve_bytes_and_append_reuse() -> Result<(), Box<dyn std::error::Error>> {
    let Some(root) = std::env::var_os("BGFORGE_TLK_CORPUS") else {
        eprintln!("SKIP native TLK corpus: set BGFORGE_TLK_CORPUS to the install parent");
        return Ok(());
    };
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    for install in ["bg2ee", "bgee", "tob"] {
        walk(&PathBuf::from(&root).join(install), &mut seen, &mut files)?;
    }
    assert_eq!(files.len(), 40);
    let mut total = 0;
    for file in files {
        let bytes = std::fs::read(file)?;
        total += bytes.len();
        let mut new = Tlk::parse(bytes.clone())?;
        let mut old = oracle::Tlk::parse(bytes.clone()).map_err(|e| e.to_string())?;
        assert!(new.validate().is_empty());
        assert_eq!(new.encode()?, bytes);
        for text in [
            b"A newly appended string.".as_slice(),
            b"A newly appended string.",
            b"\xc0\0\xff",
            b"",
        ] {
            assert_eq!(new.append(text)?, old.append(text).map_err(|e| e.to_string())?);
            assert_eq!(new.bytes(), old.bytes());
        }
    }
    assert_eq!(total, 348_646_443);
    Ok(())
}
