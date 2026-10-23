//! The mod installer without Node: compiles a mod script with the engine, runs it against an install through the
//! core, validates what it staged and places it with WeiDU's bookkeeping, as the command of a WeiDU component.
//!
//! `fginstall check [--ir] <mod.ts>`: compiles only; prints each diagnostic, or the host members the mod reaches
//! (with `--ir`, after the program's IR).
//! `fginstall run <mod.ts> --game <dir> --backup <dir> --component <n> [--var k=v ...] [--fail-after k] [--trace]`:
//! as `mods/run-mod.ts`, with the same one-line `run-mod:` JSON report.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use engine_ie::front::{HostModule, Inputs, compile};

mod host;
mod run;
mod weidu;

/// The canonical entry path and the repository it sits in.
fn repo_root(entry: &Path) -> Result<(PathBuf, PathBuf), String> {
    let entry = entry.canonicalize().map_err(|e| format!("{}: {e}", entry.display()))?;
    let root = entry
        .ancestors()
        .find(|dir| dir.join("crates/core-node/ts/generated.ts").is_file())
        .ok_or_else(|| {
            format!(
                "{}: no enclosing directory holds crates/core-node/ts/generated.ts",
                entry.display()
            )
        })?
        .to_path_buf();
    Ok((entry, root))
}

/// The API module and the host modules a mod compiles against, found beside the repository the mod sits in.
fn inputs(entry: &Path) -> Result<Inputs, String> {
    let (entry, root) = repo_root(entry)?;
    let host = |path: &str, prefix: &str| HostModule {
        path: root.join(path),
        prefix: prefix.to_owned(),
    };
    Ok(Inputs {
        entry,
        api: root.join("crates/core-node/ts/generated.ts"),
        hosts: vec![
            host("crates/core-node/ts/addon.ts", "addon"),
            host("mods/host.ts", "host"),
            host("mods/run-mod.ts", "run-mod"),
            host("mods/lib/weidu-regex.ts", "weidu-regex"),
            host("mods/lib/weidu-text.ts", "weidu-text"),
            host("mods/lib/weidu-game.ts", "weidu-game"),
        ],
    })
}

fn check(entry: &Path, dump_ir: bool) -> Result<(), String> {
    let started = std::time::Instant::now();
    match compile(inputs(entry)?) {
        Ok(program) => {
            if dump_ir {
                println!("{program:#?}");
            }
            println!(
                "{} functions, {} classes, compiled in {} ms; host members: {}",
                program.functions.len(),
                program.classes.len(),
                started.elapsed().as_millis(),
                program.host.join(" ")
            );
            Ok(())
        }
        Err(diagnostics) => {
            for d in &diagnostics {
                eprintln!("{d}");
            }
            Err(format!("{} errors", diagnostics.len()))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") if args.len() == 2 => check(&PathBuf::from(&args[1]), false),
        Some("check") if args.len() == 3 && args[1] == "--ir" => check(&PathBuf::from(&args[2]), true),
        Some("run") if args.len() >= 2 => run::run(&args[1..]),
        _ => Err(
            "usage: fginstall check [--ir] <mod.ts> | fginstall run <mod.ts> --game <dir> --backup <dir> \
                  --component <n> [--var k=v ...] [--fail-after k] [--trace]"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fginstall: {message}");
            ExitCode::FAILURE
        }
    }
}
