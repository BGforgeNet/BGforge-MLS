use args::{Args, Mode};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use transform_core::{Service, TransformResult};

mod args;
mod modules;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn write(mut stream: impl Write, bytes: &[u8]) -> io::Result<()> {
    match stream.write_all(bytes) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}
fn language(path: &Path) -> Option<bool> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "td" => Some(true),
        "tbaf" => Some(false),
        _ => None,
    }
}
fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            if !matches!(entry.file_name().to_str(), Some("node_modules" | ".git")) {
                collect(&path, files)?;
            }
        } else if kind.is_file() && language(&path).is_some() {
            files.push(path);
        }
    }
    Ok(())
}
fn transform(path: &Path) -> Result<(Vec<u8>, Vec<String>)> {
    let td =
        language(path).ok_or_else(|| format!("Unsupported file type: {} (expected .td or .tbaf)", path.display()))?;
    if fs::metadata(path)?.len() > 8 * 1024 * 1024 {
        return Err(format!("{} exceeds the 8 MiB source size limit", path.display()).into());
    }
    let text = fs::read_to_string(path)?;
    let result = modules::compile(&mut Service::default(), &std::path::absolute(path)?, text, td)?;
    match result {
        TransformResult::Success {
            mut artifacts,
            warnings,
            ..
        } => {
            if artifacts.len() != 1 {
                return Err("Transform returned no artifact".into());
            }
            let warnings = warnings
                .iter()
                .map(|warning| {
                    format!(
                        "[TD] {}:{}: {}\n",
                        path.display(),
                        warning.span.start.line + 1,
                        warning.message
                    )
                })
                .collect();
            Ok((artifacts.remove(0).bytes, warnings))
        }
        TransformResult::Refused { diagnostics } => Err(diagnostics
            .iter()
            .map(|diagnostic| {
                if diagnostic.unmapped {
                    format!("{}: {}", diagnostic.file, diagnostic.message)
                } else {
                    format!(
                        "{}:{}: {}",
                        diagnostic.file,
                        diagnostic.span.start.line + 1,
                        diagnostic.message
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            .into()),
        TransformResult::Pending { .. } => Err("Unresolved transform request".into()),
    }
}
fn process(path: &Path, mode: Mode, transformed: (Vec<u8>, Vec<String>)) -> Result<bool> {
    let (bytes, warnings) = transformed;
    for warning in warnings {
        write(io::stderr().lock(), warning.as_bytes())?;
    }
    if mode == Mode::Stdout {
        write(io::stdout().lock(), &bytes)?;
        return Ok(true);
    }
    let output = path.with_extension(if language(path) == Some(true) { "d" } else { "baf" });
    let existing = match fs::read(&output) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("{}: {error}", output.display()).into()),
    };
    if existing.as_deref() == Some(&bytes) {
        return Ok(false);
    }
    if mode == Mode::Check {
        write(
            io::stderr().lock(),
            format!("Output differs: {}\n", path.display()).as_bytes(),
        )?;
    } else {
        fs::write(&output, bytes).map_err(|error| format!("{}: {error}", output.display()))?;
        write(
            io::stdout().lock(),
            format!(
                "Transpiled: {} -> {}\n",
                path.display(),
                output.file_name().unwrap_or_default().to_string_lossy()
            )
            .as_bytes(),
        )?;
    }
    Ok(true)
}
fn run(args: Args) -> Result<bool> {
    let is_directory = fs::metadata(&args.target)?.is_dir();
    let mut files = Vec::new();
    if is_directory {
        if !args.recursive {
            return Err("Target is a directory. Use -r for recursive.".into());
        }
        collect(&args.target, &mut files)?;
        if let Some(exclusions) = args.exclude_from {
            let base = fs::canonicalize(args.exclude_base.as_ref().unwrap_or(&args.target))?;
            let excluded = fs::read_to_string(exclusions)?
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(|line| base.join(line))
                .map(|path| match fs::canonicalize(&path) {
                    Ok(path) => Ok(path),
                    Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                        Ok(path)
                    }
                    Err(error) => Err(error),
                })
                .collect::<io::Result<Vec<_>>>()?;
            files.retain(|path| !fs::canonicalize(path).is_ok_and(|path| excluded.contains(&path)));
        }
        files.sort();
        if files.is_empty() {
            return Err(format!("No .td and .tbaf files found in {}", args.target.display()).into());
        }
        if !args.quiet {
            write(
                io::stdout().lock(),
                format!("Found {} .td and .tbaf files\n", files.len()).as_bytes(),
            )?;
        }
    } else {
        files.push(args.target);
    }
    let mut changed = 0;
    let mut unchanged = 0;
    // Each bounded batch owns independent core instances; output is reported in path order.
    for batch in files.chunks(args.jobs.min(files.len())) {
        let results = std::thread::scope(|scope| {
            let threads = batch
                .iter()
                .map(|path| scope.spawn(move || transform(path)))
                .collect::<Vec<_>>();
            threads
                .into_iter()
                .map(|thread| {
                    thread
                        .join()
                        .map_err(|_| "Transform thread failed".into())
                        .and_then(|result| result)
                })
                .collect::<Vec<Result<_>>>()
        });
        for (path, result) in batch.iter().zip(results) {
            if process(path, args.mode, result?)? {
                changed += 1;
                if args.mode == Mode::Check {
                    return Ok(false);
                }
            } else {
                unchanged += 1;
            }
        }
    }
    if is_directory && !args.quiet {
        write(
            io::stdout().lock(),
            format!("\nSummary: {changed} changed, {unchanged} unchanged\n").as_bytes(),
        )?;
    }
    Ok(true)
}
fn main() -> ExitCode {
    let values = std::env::args().skip(1).collect::<Vec<_>>();
    let result = if values.is_empty() || values == ["--help"] || values == ["-h"] {
        write(io::stdout().lock(), args::HELP.as_bytes())
            .map(|()| true)
            .map_err(Into::into)
    } else if values == ["--version"] {
        write(
            io::stdout().lock(),
            concat!("fgtp ", env!("CARGO_PKG_VERSION"), "\n").as_bytes(),
        )
        .map(|()| true)
        .map_err(Into::into)
    } else {
        Args::parse(&values).and_then(run)
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            let _ = write(io::stderr().lock(), format!("fgtp: {error}\n").as_bytes());
            ExitCode::FAILURE
        }
    }
}
