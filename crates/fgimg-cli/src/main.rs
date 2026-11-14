use std::{
    io::{self, Write},
    process::ExitCode,
};

mod asset;
mod bench;
mod commands;
mod fallout;
mod files;
mod probe;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const HELP: &str = concat!(
    "fgimg bench SAMPLES BAM... [--json]\n",
    "fgimg probe GAME FLAVOUR set|members|cycles|ini|exists|files ARG... [--json]\n",
    "fgimg inspect|validate INPUT [--game GAME] [--json]\n",
    "fgimg inspect --game GAME [--json]\n",
    "fgimg export INPUT DIRECTORY [--game GAME] [--json]\n",
    "fgimg export-set GAME FLAVOUR HEX-ID DIRECTORY [--json]\n",
    "fgimg import DIRECTORY frm|fr0-fr5|bam|bamc|bamv2 OUTPUT [--json]\n",
    "fgimg convert INPUT frm|bam|bamc|bamv2 OUTPUT [--json]\n",
    "fgimg compose frm OUTPUT PART0 PART1 PART2 PART3 PART4 PART5 [--json]\n",
    "fgimg compose bam OUTPUT BASE EAST [--json]\n",
    "fgimg split frm INPUT STEM [--json]\n",
    "fgimg split bam INPUT BASE EAST [--json]"
);

fn write(mut out: impl Write, bytes: &[u8]) -> io::Result<()> {
    match out.write_all(bytes) {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.last().is_some_and(|s| s == "--json");
    if json {
        args.pop();
    }
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let result = if matches!(args.as_slice(), ["--help"] | ["help"]) {
        write(io::stdout().lock(), format!("{HELP}\n").as_bytes())
            .map(|()| true)
            .map_err(Into::into)
    } else if args == ["--version"] {
        write(
            io::stdout().lock(),
            concat!("fgimg ", env!("CARGO_PKG_VERSION"), "\n").as_bytes(),
        )
        .map(|()| true)
        .map_err(Into::into)
    } else {
        commands::run(&args).and_then(|(value, valid)| {
            let output = if json {
                serde_json::to_string(&value)?
            } else {
                serde_json::to_string_pretty(&value)?
            };
            write(io::stdout().lock(), format!("{output}\n").as_bytes())?;
            Ok(valid)
        })
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            let _ = write(io::stderr().lock(), b"fgimg: validation failed\n");
            ExitCode::FAILURE
        }
        Err(e) => {
            let _ = write(io::stderr().lock(), format!("fgimg: {e}\n").as_bytes());
            ExitCode::FAILURE
        }
    }
}
