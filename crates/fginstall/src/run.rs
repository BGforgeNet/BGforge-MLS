//! `fginstall run`: compiles the mod, runs it with the host, validates the staged writes and places them, printing
//! the `run-mod:` report line `mods/run-mod.ts` prints, so the flows read either.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use engine_ie::front::compile;
use engine_ie::interp::{Result as RunResult, Runtime};
use engine_ie::value::{Key, Value};
use indexmap::IndexMap;
use serde_json::{Map, Value as Json, json};
use session_ie::Session;

use crate::host::{MOD_HOST, ModHost, NATIVE};

/// The game predicates of `mods/lib/weidu-game.ts`.
#[derive(Debug, Clone, Copy)]
pub enum Predicate {
    GameIs,
    EngineIs,
    GameIncludes,
}

struct Markers {
    tutu: bool,
    bgt: bool,
    ca: bool,
    iwdinbg2: bool,
    eet: bool,
    bg2: bool,
    tob: bool,
    iwd2: bool,
    pst: bool,
    bg1: bool,
    tosc: bool,
    iwd1: bool,
    how: bool,
    tolm: bool,
    ttsc: bool,
    bgee: bool,
    bg2ee: bool,
    iwdee: bool,
    pstee: bool,
}

fn markers(exists: &mut dyn FnMut(&str) -> RunResult<bool>, game_check: bool) -> RunResult<Markers> {
    let mut conversion = |file: &str| -> RunResult<bool> { if game_check { exists(file) } else { Ok(false) } };
    let (tutu, bgt, ca, iwdinbg2, eet) = (
        conversion("fw0125.are")?,
        conversion("ar7200.are")?,
        conversion("tc1300.are")?,
        conversion("ar9201.are")?,
        conversion("eet.flag")?,
    );
    Ok(Markers {
        tutu,
        bgt,
        ca,
        iwdinbg2,
        eet,
        bg2: exists("ar0083.are")?,
        tob: exists("ar6111.are")?,
        iwd2: exists("ar6050.are")?,
        pst: exists("ar0104a.are")?,
        bg1: exists("ar0125.are")?,
        tosc: exists("ar2003.are")?,
        iwd1: exists("ar2116.are")?,
        how: exists("ar9109.are")?,
        tolm: exists("ar9715.are")?,
        ttsc: exists("fw2003.are")?,
        bgee: exists("oh1000.are")?,
        bg2ee: exists("oh6000.are")?,
        iwdee: exists("howparty.2da")?,
        pstee: exists("pstchar.2da")?,
    })
}

fn is(name: &str, m: &Markers) -> RunResult<bool> {
    Ok(match name.to_ascii_uppercase().as_str() {
        "BG2" | "SOA" => m.bg2 && !m.tutu && !m.tob && !m.ca && !m.iwdinbg2,
        "TOB" => m.bg2 && !m.tutu && m.tob && !m.ca && !m.iwdinbg2 && !m.bg2ee,
        "IWD2" => m.iwd2,
        "PST" => m.pst && !m.pstee,
        "BG1" => m.bg1 && !m.tosc && !m.bg2,
        "TOTSC" => m.bg1 && m.tosc && !m.bg2 && !m.iwd1 && !m.bgee,
        "IWD" | "IWD1" => m.iwd1 && !m.how && !m.tolm && !m.bg2,
        "HOW" => m.iwd1 && m.how && !m.tolm && !m.bg2,
        "TOTLM" => m.iwd1 && m.how && m.tolm && !m.bg2 && !m.iwdee,
        "TUTU" => m.tutu && !m.ttsc,
        "TUTU_TOTSC" | "TUTU+TOTSC" => m.tutu && m.ttsc,
        "BGT" => m.bgt,
        "CA" => m.ca,
        "IWD-IN-BG2" | "IWD_IN_BG2" | "IWDINBG2" => m.bg2 && m.iwdinbg2,
        "BG2EE" => m.bg2ee && !m.eet,
        "BGEE" => m.bgee && !m.bg2ee && !m.eet,
        "IWDEE" => m.iwdee,
        "PSTEE" => m.pstee,
        "EET" => m.eet,
        other => return Err(engine_ie::interp::error(format!("GAME_IS has no rule for {other}"))),
    })
}

/// `GAME_IS`, `ENGINE_IS` or `GAME_INCLUDES` over the space-separated `names`, each marker file tested through
/// `exists`.
///
/// # Errors
/// A name without a rule, or what `exists` throws.
pub fn game_predicate(
    kind: Predicate,
    names: &str,
    exists: &mut dyn FnMut(&str) -> RunResult<bool>,
) -> RunResult<bool> {
    let (list, game_check) = match kind {
        Predicate::GameIs => (names.to_owned(), true),
        Predicate::EngineIs => (names.to_owned(), false),
        Predicate::GameIncludes => {
            let games = match names.to_ascii_uppercase().as_str() {
                "BG1" => "BG1 TOTSC TUTU TUTU_TOTSC BGT BGEE EET",
                "TOTSC" => "TOTSC TUTU_TOTSC BGT BGEE EET",
                "BG2" | "SOA" => "SOA TOB BGT BG2EE EET",
                "TOB" => "TOB BGT BG2EE EET",
                "PST" => "PST PSTEE",
                "IWD1" | "IWD" => "IWD HOW TOTLM IWD_IN_BG2 IWDEE",
                "HOW" => "HOW TOTLM IWD_IN_BG2 IWDEE",
                "TOTLM" => "TOTLM IWD_IN_BG2 IWDEE",
                "IWD2" => "IWD2",
                "CA" => "CA",
                other => {
                    return Err(engine_ie::interp::error(format!(
                        "GAME_INCLUDES has no rule for {other}"
                    )));
                }
            };
            (games.to_owned(), true)
        }
    };
    let m = markers(exists, game_check)?;
    for name in list.split([' ', '\t']).filter(|n| !n.is_empty()) {
        if is(name, &m)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn json_of(value: &Value) -> Json {
    match value {
        Value::Num(n) => json!(n),
        Value::Str(s) => json!(&**s),
        Value::Bool(b) => json!(b),
        Value::Record(r) => Json::Object(r.borrow().iter().map(|(k, v)| (k.to_string(), json_of(v))).collect()),
        Value::Array(a) => Json::Array(a.borrow().iter().map(json_of).collect()),
        Value::Undefined
        | Value::Null
        | Value::Bytes(_)
        | Value::Map(_)
        | Value::Set(_)
        | Value::Object(_)
        | Value::Func(_)
        | Value::Host(_)
        | Value::Error(_) => Json::Null,
    }
}

struct Options {
    script: PathBuf,
    game: PathBuf,
    backup: String,
    component: u32,
    vars: Vec<(String, String)>,
    fail_after: Option<usize>,
    corrupt_staged: Option<String>,
    trace: bool,
}

/// Points one staged item's equipping-effect range past its effects, for the control that validation refuses a
/// broken document; the header offsets come from the spec export the core was built from, as in `mods/run-mod.ts`.
fn corrupt(session: &mut Session, script: &std::path::Path, resref: &str) -> Result<(), String> {
    let (_, root) = crate::repo_root(script)?;
    let path = root.join("crates/formats-ie/spec/itm.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let exported: Json = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let offset = |field: &str| -> Result<usize, String> {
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

fn options(args: &[String]) -> Result<Options, String> {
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
            "--component" => component = Some(value()?.parse::<u32>().map_err(|e| format!("--component: {e}"))?),
            "--fail-after" => fail_after = Some(value()?.parse::<usize>().map_err(|e| format!("--fail-after: {e}"))?),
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
    Ok(Options {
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

fn ms(since: &mut Instant) -> u128 {
    let elapsed = since.elapsed().as_millis();
    *since = Instant::now();
    elapsed
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = options(args)?;
    let mut mark = Instant::now();
    let mut phases = Map::new();
    let program = compile(crate::inputs(&o.script)?)
        .map_err(|ds| ds.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))?;
    phases.insert("compileMs".to_owned(), json!(ms(&mut mark)));
    let session = Session::open(&o.game)?;
    let mut host = ModHost::new(session, i64::from(o.component), &program.host, o.trace)?;
    phases.insert("openMs".to_owned(), json!(ms(&mut mark)));
    let message = |thrown: Value| {
        if let Value::Error(m) = thrown {
            m.to_string()
        } else {
            format!("uncaught {thrown}")
        }
    };
    let rt = Runtime::new(&program, &mut host).map_err(message)?;
    // Classes are compiled only where the mod reaches them, so a mod that never touches its game has no Game class
    // and nothing can read the argument.
    let game = match program.classes.iter().position(|c| c.name == "Game") {
        Some(class) => rt
            .instantiate(class, vec![Value::Host(NATIVE)], &mut host)
            .map_err(message)?,
        None => Value::Undefined,
    };
    let mut vars = IndexMap::new();
    for (k, v) in &o.vars {
        vars.insert(Key::Str(Rc::from(k.as_str())), Value::str(v));
    }
    let vars = Value::Map(Rc::new(std::cell::RefCell::new(vars)));
    let report = rt
        .run(vec![game, vars, Value::Host(MOD_HOST)], &mut host)
        .map_err(message)?;
    phases.insert("runMs".to_owned(), json!(ms(&mut mark)));
    if let Some(resref) = &o.corrupt_staged {
        corrupt(&mut host.session, &o.script, resref)?;
    }

    let refusals = host.session.validate_staged();
    let mut warnings: BTreeMap<String, usize> = BTreeMap::new();
    for f in host.session.staged_findings() {
        if f.severity == "warning" {
            *warnings.entry(f.code).or_default() += 1;
        }
    }
    phases.insert("validateMs".to_owned(), json!(ms(&mut mark)));
    if !refusals.is_empty() {
        for r in &refusals {
            eprintln!("run-mod: refused {}: {}", r.resref, r.message);
        }
        return Err(format!("{} staged documents refused; nothing placed", refusals.len()));
    }
    let placed = host.session.place(&o.backup, o.component, o.fail_after)?;
    phases.insert("placeMs".to_owned(), json!(ms(&mut mark)));
    let Value::Record(report) = &report else {
        return Err(format!("the mod returned {}, not a report", report.kind()));
    };
    let field = |name: &str| report.borrow().get(name).map_or(Json::Null, json_of);
    let mod_phases = field("phases");
    println!(
        "run-mod: {}",
        json!({
            "staged": host.session.staged_count(),
            "placed": placed,
            "phases": phases,
            "warnings": warnings,
            "counts": field("counts"),
            "modPhases": if mod_phases.is_null() { json!({}) } else { mod_phases },
        })
    );
    Ok(())
}
