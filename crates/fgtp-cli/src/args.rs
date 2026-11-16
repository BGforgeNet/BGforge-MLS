use crate::Result;
use std::path::PathBuf;

pub const HELP: &str = "Usage: fgtp <file.td|file.tbaf|dir> [--save] [--check] [-r] [-q]\n\nNative fgtp checks TD/TBAF rules in the core. It does not run a full TypeScript type check.\nUse the npm fgtp command for the default full TypeScript type check.\n\n  --save              Write .d or .baf beside the source (default: stdout)\n  --check             Exit 1 when an output is missing or stale; write nothing\n  -r, --recursive     Process directories recursively\n  -q, --quiet         Suppress directory counts and summary\n  --jobs <n>          Maximum parallel file transforms (default: 1)\n  --exclude-from <p>  Skip listed files (# comments and blanks ignored)\n  --exclude-base <d>  Resolve exclusions against this directory (default: target)\n  --no-typecheck      Accepted for compatibility; core rules are always checked\n  --help              Show this help\n  --version           Show the version\n\n.tssl is compiled by the separate tssl command. No game install or WeiDU is required.\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Stdout,
    Save,
    Check,
}
#[derive(Debug)]
pub struct Args {
    pub target: PathBuf,
    pub mode: Mode,
    pub recursive: bool,
    pub quiet: bool,
    pub jobs: usize,
    pub exclude_from: Option<PathBuf>,
    pub exclude_base: Option<PathBuf>,
}
impl Args {
    pub fn parse(values: &[String]) -> Result<Self> {
        let mut args = Self {
            target: PathBuf::new(),
            mode: Mode::Stdout,
            recursive: false,
            quiet: false,
            jobs: 1,
            exclude_from: None,
            exclude_base: None,
        };
        let mut values = values.iter();
        let mut options = true;
        while let Some(value) = values.next() {
            let (flag, inline) = value
                .split_once('=')
                .map_or((value.as_str(), None), |(key, value)| (key, Some(value)));
            let mut parameter = || {
                inline
                    .or_else(|| values.next().map(String::as_str))
                    .ok_or_else(|| format!("{flag} requires a value"))
            };
            match flag {
                "--" if options => options = false,
                "--save" | "--check" if options => {
                    if args.mode != Mode::Stdout {
                        return Err("Only one of --save and --check may be used".into());
                    }
                    args.mode = if flag == "--save" { Mode::Save } else { Mode::Check };
                }
                "-r" | "--recursive" if options => args.recursive = true,
                "-q" | "--quiet" if options => args.quiet = true,
                "--no-typecheck" if options => {}
                "--jobs" if options => {
                    args.jobs = parameter()?.parse()?;
                    if args.jobs == 0 {
                        return Err("--jobs must be a positive integer".into());
                    }
                }
                "--exclude-from" if options => args.exclude_from = Some(parameter()?.into()),
                "--exclude-base" if options => args.exclude_base = Some(parameter()?.into()),
                _ if options && value.starts_with('-') => return Err(format!("Unknown option `{value}`").into()),
                _ if args.target.as_os_str().is_empty() => args.target = value.into(),
                _ => return Err("Expected one file or directory".into()),
            }
        }
        if args.target.as_os_str().is_empty() {
            return Err("Expected a file or directory; use --help".into());
        }
        Ok(args)
    }
}
