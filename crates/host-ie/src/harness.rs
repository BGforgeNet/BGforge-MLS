//! A run as `fginstall run` and `mods/run-mod.ts` do it, around an engine binding: the options, then validating the
//! staged writes, placing them with WeiDU's bookkeeping and printing the `run-mod:` report line the flows read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Map, Value as Json, json};
use session_ie::Session;

use crate::ops::{Result, State};

/// `<mod.ts> --game <dir> --backup <dir> --component <n> [--var k=v ...] [--fail-after k] [--corrupt-staged r]
/// [--trace]`.
#[derive(Debug)]
pub struct Options {
    pub script: PathBuf,
    pub game: PathBuf,
    pub backup: String,
    pub component: u32,
    pub vars: Vec<(String, String)>,
    pub fail_after: Option<usize>,
    pub corrupt_staged: Option<String>,
    pub trace: bool,
}

impl Options {
    /// # Errors
    /// A missing required option, an unknown one, or a malformed value.
    pub fn parse(args: &[String]) -> Result<Self> {
        // `--flag=value` splits into two arguments, as Node's parseArgs reads it.
        let split: Vec<String> = args
            .iter()
            .flat_map(|a| match a.split_once('=').filter(|(f, _)| f.starts_with("--")) {
                Some((f, v)) => vec![f.to_owned(), v.to_owned()],
                None => vec![a.clone()],
            })
            .collect();
        let mut it = split.iter();
        let script = it.next().ok_or("the mod script path is required")?;
        let (mut game, mut backup, mut component, mut vars, mut fail_after, mut corrupt_staged, mut trace) =
            (None, None, None, Vec::new(), None, None, false);
        while let Some(flag) = it.next() {
            let mut value = || it.next().cloned().ok_or_else(|| format!("{flag} takes a value"));
            match flag.as_str() {
                "--game" => game = Some(value()?),
                "--backup" => backup = Some(value()?),
                "--component" => {
                    component = Some(value()?.parse::<u32>().map_err(|e| format!("--component: {e}"))?);
                }
                "--fail-after" => {
                    fail_after = Some(value()?.parse::<usize>().map_err(|e| format!("--fail-after: {e}"))?);
                }
                "--var" => {
                    let v = value()?;
                    let (k, val) = v
                        .split_once('=')
                        .filter(|(k, _)| !k.is_empty())
                        .ok_or_else(|| format!("--var takes key=value, got {v}"))?;
                    vars.push((k.to_owned(), val.to_owned()));
                }
                "--corrupt-staged" => corrupt_staged = Some(value()?),
                "--trace" => trace = true,
                other => return Err(format!("unknown option {other}")),
            }
        }
        Ok(Self {
            script: PathBuf::from(script),
            game: PathBuf::from(game.ok_or("--game is required")?),
            backup: backup.ok_or("--backup is required")?,
            component: component.ok_or("--component is required")?,
            vars,
            fail_after,
            corrupt_staged,
            trace,
        })
    }

    /// The `--var` values as a JSON object, for the bootstrap's `Map`.
    pub fn vars_json(&self) -> String {
        Json::Object(
            self.vars
                .iter()
                .map(|(k, v)| (k.clone(), Json::String(v.clone())))
                .collect(),
        )
        .to_string()
    }
}

/// Milliseconds since `since`, which restarts.
pub fn lap(since: &mut Instant) -> u128 {
    let elapsed = since.elapsed().as_millis();
    *since = Instant::now();
    elapsed
}

/// Points one staged item's equipping-effect range past its effects, for the control that validation refuses a
/// broken document; the header offsets come from the spec export the core was built from.
fn corrupt(session: &mut Session, root: &Path, resref: &str) -> Result<()> {
    let path = root.join("crates/formats-ie/spec/itm.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let exported: Json = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let offset = |field: &str| -> Result<usize> {
        exported["structs"]["header"]["fields"]
            .as_array()
            .and_then(|fields| fields.iter().find(|f| f["name"] == field))
            .and_then(|f| f["offset"].as_u64())
            .and_then(|o| usize::try_from(o).ok())
            .ok_or_else(|| format!("the ITM export has no header field {field}"))
    };
    let mut bytes = session
        .staged_bytes(resref, "itm")?
        .ok_or_else(|| format!("--corrupt-staged {resref}: the mod did not stage it"))?;
    for (field, value) in [("featureBlocksIndex", 0xffff_u16), ("featureBlocksCount", 1)] {
        let at = offset(field)?;
        bytes
            .get_mut(at..at + 2)
            .ok_or_else(|| format!("--corrupt-staged {resref}: shorter than its header"))?
            .copy_from_slice(&value.to_le_bytes());
    }
    session.stage_raw_for_test(resref, "itm", bytes)
}

/// After the mod ran: validates what it staged, places it and prints the report line. `report` is the mod's return
/// value as JSON, `phases` the run's own timings so far; `root` is this repository when the mod sits in it, which the
/// `--corrupt-staged` control needs for the spec export.
///
/// # Errors
/// A refused document (nothing is placed), a placement failure, or a report that is not an object.
pub fn finish(
    mut state: State,
    o: &Options,
    root: Option<&Path>,
    report: &str,
    mut phases: Map<String, Json>,
    mut mark: Instant,
) -> Result<()> {
    if let Some(resref) = &o.corrupt_staged {
        let root = root.ok_or("--corrupt-staged needs a mod inside the repository, for the ITM spec export")?;
        corrupt(&mut state.session, root, resref)?;
    }
    let refusals = state.session.validate_staged();
    let mut warnings: BTreeMap<String, usize> = BTreeMap::new();
    for f in state.session.staged_findings() {
        if f.severity == "warning" {
            *warnings.entry(f.code).or_default() += 1;
        }
    }
    phases.insert("validateMs".to_owned(), json!(lap(&mut mark)));
    if !refusals.is_empty() {
        for r in &refusals {
            eprintln!("run-mod: refused {}: {}", r.resref, r.message);
        }
        return Err(format!("{} staged documents refused; nothing placed", refusals.len()));
    }
    let placed = state.session.place(&o.backup, o.component, o.fail_after)?;
    phases.insert("placeMs".to_owned(), json!(lap(&mut mark)));
    let report: Json = serde_json::from_str(report).map_err(|e| format!("the mod's report: {e}"))?;
    let Json::Object(report) = report else {
        return Err(format!("the mod returned {report}, not a report"));
    };
    let mod_phases = report.get("phases").cloned().unwrap_or_else(|| json!({}));
    println!(
        "run-mod: {}",
        json!({
            "staged": state.session.staged_count(),
            "placed": placed,
            "phases": phases,
            "warnings": warnings,
            "counts": report.get("counts").cloned().unwrap_or(Json::Null),
            "modPhases": mod_phases,
        })
    );
    Ok(())
}
