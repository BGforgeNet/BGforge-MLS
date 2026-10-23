//! `fgbin script inventory <file>...`: what mod scripts use, merged over the files given, as the input to the
//! engine subset's definition (`crates/engine-ie/SUBSET.md`). One section per kind, one `name count` line each.

use std::fs;
use std::path::Path;

use engine_ie::inventory::{Inventory, inventory};

pub fn list(files: &[&str]) -> Result<(), String> {
    let mut all = Inventory::default();
    for file in files {
        let source = fs::read_to_string(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
        all.merge(&inventory(file, &source)?);
    }
    for (title, entries) in [
        ("nodes", &all.nodes),
        ("methods", &all.methods),
        ("constructors", &all.constructors),
        ("statics", &all.statics),
    ] {
        println!("## {title}");
        for (name, count) in entries {
            println!("{name} {count}");
        }
    }
    println!("## imports");
    for (specifier, names) in &all.imports {
        println!("{specifier} {}", names.join(","));
    }
    Ok(())
}
