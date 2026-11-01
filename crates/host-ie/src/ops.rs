//! The host operations a mod reaches: `NativeCore` (`crates/core-node/ts/addon.ts`, over the `session-ie` session),
//! `ModHost` (`mods/host.ts`, the DLG and BCS text passes) and `mods/lib/weidu-*.ts`, each to the TypeScript one it
//! stands for. Arguments count from 0 (a method's receiver is not one).
//!
//! An operation that calls back into the script (a text patch, a regex replacement, a game predicate) holds no borrow
//! of the host's state during the call: the callback may reach the host again.

// A match over an argument's variants names the ones a member accepts and ends in one arm that fails with a type
// error; a variant added later lands there, where a run fails loudly rather than miscomputing.
#![expect(clippy::wildcard_enum_match_arm, reason = "one type-error arm per argument")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use scripts_ie::bcs::{self, BafCompiler, Engine, Symbols};
use scripts_ie::dlg;
use session_ie::{ItemPlacement, Session};

use crate::game::{Predicate, game_predicate};
use crate::value::Val;
use crate::weidu::{self, StrRegex};

pub type Result<T> = std::result::Result<T, String>;

/// Calls a script function with arguments; the binding's hook into its engine.
pub type Callback<'c, F> = dyn FnMut(&F, Vec<Val<F>>) -> Result<Val<F>> + 'c;

/// Which object or module a member belongs to, as the binding exposes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// `NativeCore`: the object `Game` is built over.
    Core,
    /// `ModHost`: the mod's third argument.
    ModHost,
    /// A function a native module exports (`mods/lib/<module>.ts`).
    Module(&'static str),
}

macro_rules! ops {
    ($($owner:expr, $name:literal => $op:ident;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Op { $($op,)* }
        /// Every member, its owner and the name the script calls it by.
        pub const OPS: &[(Owner, &str, Op)] = &[$(($owner, $name, Op::$op),)*];
    };
}

ops! {
    Owner::Core, "list" => List;
    Owner::Core, "exists" => Exists;
    Owner::Core, "read" => Read;
    Owner::Core, "openDoc" => OpenDoc;
    Owner::Core, "close" => Close;
    Owner::Core, "getInt" => GetInt;
    Owner::Core, "getText" => GetText;
    Owner::Core, "getInts" => GetInts;
    Owner::Core, "setInt" => SetInt;
    Owner::Core, "setText" => SetText;
    Owner::Core, "setInts" => SetInts;
    Owner::Core, "count" => Count;
    Owner::Core, "removeAbility" => RemoveAbility;
    Owner::Core, "removeEffect" => RemoveEffect;
    Owner::Core, "addEffect" => AddEffect;
    Owner::Core, "creSlot" => CreSlot;
    Owner::Core, "creSetSlot" => CreSetSlot;
    Owner::Core, "creRemoveItem" => CreRemoveItem;
    Owner::Core, "creAddItem" => CreAddItem;
    Owner::Core, "creReplaceItem" => CreReplaceItem;
    Owner::Core, "removeItem" => RemoveItem;
    Owner::Core, "containerItems" => ContainerItems;
    Owner::Core, "validate" => Validate;
    Owner::Core, "commit" => Commit;
    Owner::Core, "stageBytes" => StageBytes;
    Owner::Core, "tlkAppend" => TlkAppend;
    Owner::Core, "keyDisable" => KeyDisable;
    Owner::Core, "stagedCount" => StagedCount;
    Owner::ModHost, "readText" => ReadText;
    Owner::ModHost, "fileExistsInGame" => FileExistsInGame;
    Owner::ModHost, "dialogActions" => DialogActions;
    Owner::ModHost, "patchDialogActions" => PatchDialogActions;
    Owner::ModHost, "scriptText" => ScriptText;
    Owner::ModHost, "patchScriptText" => PatchScriptText;
    Owner::ModHost, "replaceScriptBlock" => ReplaceScriptBlock;
    Owner::Module("weidu-regex"), "stringMatchesRegexp" => StringMatchesRegexp;
    Owner::Module("weidu-regex"), "replaceEvaluate" => ReplaceEvaluate;
    Owner::Module("weidu-regex"), "globalReplace" => GlobalReplace;
    Owner::Module("weidu-text"), "read2daEntriesNow" => Read2daEntriesNow;
    Owner::Module("weidu-text"), "readTra" => ReadTra;
    Owner::Module("weidu-game"), "gameIs" => GameIs;
    Owner::Module("weidu-game"), "engineIs" => EngineIs;
    Owner::Module("weidu-game"), "gameIncludes" => GameIncludes;
}

fn arg<F: Clone>(args: &[Val<F>], i: usize) -> Val<F> {
    args.get(i).cloned().unwrap_or(Val::Undefined)
}

fn num<F>(args: &[Val<F>], i: usize) -> Result<i64> {
    match args.get(i) {
        Some(Val::Num(n)) if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 =>
        {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "an integral value below 2^53, checked above"
            )]
            Ok(*n as i64)
        }
        Some(Val::Num(n)) => Err(format!("argument {i}: {n} is not an integer")),
        other => Err(format!(
            "argument {i}: expected a number, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

fn index<F>(args: &[Val<F>], i: usize) -> Result<usize> {
    usize::try_from(num(args, i)?).map_err(|_| format!("argument {i}: a negative index"))
}

fn u32_arg<F>(args: &[Val<F>], i: usize) -> Result<u32> {
    u32::try_from(num(args, i)?).map_err(|_| format!("argument {i}: out of range"))
}

fn text<F>(args: &[Val<F>], i: usize) -> Result<&str> {
    match args.get(i) {
        Some(Val::Str(s)) => Ok(s),
        other => Err(format!(
            "argument {i}: expected a string, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

fn boolean<F>(args: &[Val<F>], i: usize) -> Result<bool> {
    match args.get(i) {
        Some(Val::Bool(b)) => Ok(*b),
        other => Err(format!(
            "argument {i}: expected a boolean, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

fn bytes<F>(args: &[Val<F>], i: usize) -> Result<&[u8]> {
    match args.get(i) {
        Some(Val::Bytes(b)) => Ok(b),
        other => Err(format!(
            "argument {i}: expected bytes, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

fn func<F>(args: &[Val<F>], i: usize) -> Result<&F> {
    match args.get(i) {
        Some(Val::Func(f)) => Ok(f),
        other => Err(format!(
            "argument {i}: expected a function, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

fn strings<F>(value: &Val<F>) -> Result<Vec<String>> {
    match value {
        Val::Array(items) => items
            .iter()
            .map(|v| match v {
                Val::Str(s) => Ok(s.clone()),
                other => Err(format!("expected strings, got {}", other.kind())),
            })
            .collect(),
        other => Err(format!("expected an array of strings, got {}", other.kind())),
    }
}

fn nums<F>(value: Option<&Val<F>>) -> Result<Vec<i64>> {
    match value {
        Some(Val::Array(items)) => (0..items.len()).map(|i| num(items, i)).collect(),
        other => Err(format!(
            "expected an array of numbers, got {}",
            other.map_or("nothing", Val::kind)
        )),
    }
}

/// One byte per character, as the TypeScript side reads a file's text.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn to_latin1(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).map_err(|_| format!("{c:?} is not a single byte")))
        .collect()
}

fn ascii_lower(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(u8::to_ascii_lowercase).collect()
}

/// A search for any of a set of strings, ASCII case folded: one pass over a file however many strings there are.
fn literal_set(needles: &[String]) -> Result<regex::bytes::Regex> {
    let alternatives: Vec<String> = needles.iter().map(|n| regex::escape(n)).collect();
    regex::bytes::RegexBuilder::new(&alternatives.join("|"))
        .case_insensitive(true)
        .unicode(false)
        .build()
        .map_err(|e| format!("the pre-check over {} strings: {e}", needles.len()))
}

fn finding<F>(f: session_ie::Finding) -> Val<F> {
    Val::Record(vec![
        ("severity".to_owned(), Val::Str(f.severity)),
        ("code".to_owned(), Val::Str(f.code)),
        ("path".to_owned(), f.path.map_or(Val::Null, Val::Str)),
        ("message".to_owned(), Val::Str(f.message)),
    ])
}

fn returned_text<F>(value: Val<F>, what: &str) -> Result<String> {
    match value {
        Val::Str(s) => Ok(s),
        other => Err(format!("{what} returned {}", other.kind())),
    }
}

/// The host's mutable state: the session the mod stages into, and caches.
#[derive(Debug)]
pub struct State {
    pub session: Session,
    game_dir: PathBuf,
    component: i64,
    regexes: HashMap<(String, bool), Rc<StrRegex>>,
    /// The text passes' pre-checks, by string list: a pass over every dialog asks the same list each time.
    prechecks: HashMap<Vec<String>, regex::bytes::Regex>,
    /// The install's script tables, loaded on the first script pass, for the BG-family script conventions.
    compiler: Option<BafCompiler>,
}

impl State {
    /// Whether `bytes` hold any of `needles`, ASCII case folded; an empty needle is in every file.
    fn contains_any(&mut self, bytes: &[u8], needles: Vec<String>) -> Result<bool> {
        if needles.is_empty() {
            return Ok(false);
        }
        if needles.iter().any(String::is_empty) {
            return Ok(true);
        }
        if let Some(found) = self.prechecks.get(&needles) {
            return Ok(found.is_match(bytes));
        }
        let set = literal_set(&needles)?;
        let found = set.is_match(bytes);
        self.prechecks.insert(needles, set);
        Ok(found)
    }

    fn regex(&mut self, pattern: &str, fold: bool) -> Result<Rc<StrRegex>> {
        if let Some(r) = self.regexes.get(&(pattern.to_owned(), fold)) {
            return Ok(r.clone());
        }
        let r = Rc::new(StrRegex::new(pattern, fold)?);
        self.regexes.insert((pattern.to_owned(), fold), r.clone());
        Ok(r)
    }

    fn compiler(&mut self) -> Result<&mut BafCompiler> {
        if self.compiler.is_none() {
            let mut tables = Vec::new();
            for name in self.session.list("ids")? {
                let bytes = self.session.read(&name, "ids")?;
                tables.push((name, bytes));
            }
            self.compiler = Some(BafCompiler::new(Symbols::from_tables(tables), Engine::Bg));
        }
        self.compiler
            .as_mut()
            .ok_or_else(|| "the script tables did not load".to_owned())
    }

    fn decompile(&mut self, bytes: &[u8]) -> Result<String> {
        let script = bcs::read(bytes)?;
        let c = self.compiler()?;
        Ok(bcs::decompile(&script, c.symbols(), c.engine()))
    }

    fn compile(&mut self, source: &str) -> Result<Vec<u8>> {
        let src = to_latin1(source)?;
        self.compiler()?.compile(&src)
    }

    fn file_exists_in_game(&self, file: &str) -> Result<bool> {
        if let Some((name, ext)) = file.rsplit_once('.')
            && !name.is_empty()
            && session_ie::type_of(ext).is_ok()
        {
            return self.session.exists(name, ext);
        }
        // A file of no resource type is looked for as a loose file in override, as WeiDU does.
        let override_dir = self.game_dir.join("override");
        let unreadable = |e: std::io::Error| format!("{}: {e}", override_dir.display());
        let entries = match std::fs::read_dir(&override_dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(unreadable(e)),
        };
        for entry in entries {
            if entry
                .map_err(unreadable)?
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(file)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `REPLACE_BCS_BLOCK CASE_INSENSITIVE`, as `mods/host.ts` does it.
    fn replace_block(&mut self, resref: &str, old_baf: &str, new_baf: &str) -> Result<bool> {
        let mut body = |baf: &str| -> Result<Vec<u8>> {
            let compiled = self.compile(baf)?;
            // Between the opening SC line and the closing one, without the line end before SC, as WeiDU cuts it.
            let start = compiled.iter().position(|&b| b == b'\n').map_or(0, |p| p + 1);
            let end = compiled
                .iter()
                .rposition(|&b| b == b'S')
                .map_or(0, |p| p.saturating_sub(1));
            Ok(compiled.get(start..end.max(start)).unwrap_or(&[]).to_vec())
        };
        let find = body(old_baf)?;
        let replace = body(new_baf)?;
        if find.is_empty() {
            return Err(format!("{resref}.bcs: the block to replace compiles to nothing"));
        }
        let original = self.session.read(resref, "bcs")?;
        let folded = ascii_lower(&original);
        let needle = ascii_lower(&find);
        let mut out = Vec::with_capacity(original.len());
        let (mut from, mut at, mut hits) = (0, 0, 0);
        while at + needle.len() <= folded.len() {
            if folded[at..at + needle.len()] == needle[..] {
                out.extend_from_slice(&original[from..at]);
                out.extend_from_slice(&replace);
                from = at + needle.len();
                if replace.is_empty() && original.get(from) == Some(&b'\n') {
                    from += 1;
                }
                at = from;
                hits += 1;
            } else {
                at += 1;
            }
        }
        if hits == 0 {
            return Ok(false);
        }
        out.extend_from_slice(&original[from..]);
        bcs::read(&out)?;
        self.session.stage_bytes(resref, "bcs", out)?;
        Ok(true)
    }
}

/// The host a binding drives: one per run.
#[derive(Debug)]
pub struct Host {
    state: RefCell<State>,
    trace: bool,
}

impl Host {
    pub fn new(session: Session, component: i64, trace: bool) -> Self {
        Self {
            state: RefCell::new(State {
                game_dir: session.game_dir().to_path_buf(),
                session,
                component,
                regexes: HashMap::new(),
                prechecks: HashMap::new(),
                compiler: None,
            }),
            trace,
        }
    }

    /// `ModHost.component`.
    pub fn component(&self) -> i64 {
        self.state.borrow().component
    }

    pub fn into_state(self) -> State {
        self.state.into_inner()
    }

    /// Runs one operation. `call` runs a script function the operation was given.
    ///
    /// # Errors
    /// A bad argument, what the core refuses, or what a callback fails with.
    pub fn call<F: Clone>(&self, op: Op, args: &[Val<F>], call: &mut Callback<'_, F>) -> Result<Val<F>> {
        if self.trace {
            let name = OPS.iter().find(|(_, _, o)| *o == op).map_or("?", |(_, n, _)| n);
            let shown: Vec<String> = args.iter().take(4).map(Val::show).collect();
            eprintln!("host {name} {}", shown.join(" "));
        }
        match op {
            Op::PatchDialogActions => return self.patch_dialog(args, call),
            Op::PatchScriptText => return self.patch_script(args, call),
            Op::ReplaceEvaluate => return self.replace_evaluate(args, call),
            Op::GameIs => return Self::predicate(args, call, Predicate::GameIs),
            Op::EngineIs => return Self::predicate(args, call, Predicate::EngineIs),
            Op::GameIncludes => return Self::predicate(args, call, Predicate::GameIncludes),
            _ => {}
        }
        let mut st = self.state.borrow_mut();
        let a = args;
        let s = &mut st.session;
        let undefined = |r: Result<()>| r.map(|()| Val::Undefined);
        Ok(match op {
            Op::List => Val::Array(s.list(text(a, 0)?)?.into_iter().map(Val::Str).collect()),
            Op::Exists => Val::Bool(s.exists(text(a, 0)?, text(a, 1)?)?),
            Op::Read => Val::Bytes(s.read(text(a, 0)?, text(a, 1)?)?),
            Op::OpenDoc => Val::int(s.open_doc(text(a, 0)?, text(a, 1)?)?),
            Op::Close => undefined(s.close(num(a, 0)?))?,
            Op::GetInt => Val::int(s.get_int(num(a, 0)?, u32_arg(a, 1)?, u32_arg(a, 2)?, text(a, 3)?)?),
            Op::GetText => Val::Str(s.get_text(num(a, 0)?, u32_arg(a, 1)?, u32_arg(a, 2)?, text(a, 3)?)?),
            Op::GetInts => Val::Array(
                s.get_ints(num(a, 0)?, u32_arg(a, 1)?, u32_arg(a, 2)?, text(a, 3)?)?
                    .into_iter()
                    .map(Val::int)
                    .collect(),
            ),
            Op::SetInt | Op::SetText | Op::SetInts => {
                let v = match op {
                    Op::SetInt => session_ie::Value::Int(num(a, 4)?),
                    Op::SetText => session_ie::Value::Chars(text(a, 4)?.as_bytes().to_vec()),
                    _ => session_ie::Value::Ints(nums(a.get(4))?),
                };
                undefined(s.set(num(a, 0)?, u32_arg(a, 1)?, u32_arg(a, 2)?, text(a, 3)?, &v))?
            }
            Op::Count => Val::int(i64::from(s.count(num(a, 0)?, u32_arg(a, 1)?)?)),
            Op::RemoveAbility => undefined(s.remove_ability(num(a, 0)?, index(a, 1)?))?,
            Op::RemoveEffect => undefined(s.remove_effect(num(a, 0)?, index(a, 1)?))?,
            Op::AddEffect => {
                let ability = match a.get(1) {
                    None | Some(Val::Undefined) => None,
                    Some(_) => Some(index(a, 1)?),
                };
                Val::count(s.add_effect(num(a, 0)?, ability)?)
            }
            Op::CreSlot => Val::int(s.cre_slot(num(a, 0)?, index(a, 1)?)?),
            Op::CreSetSlot => undefined(s.cre_set_slot(num(a, 0)?, index(a, 1)?, num(a, 2)?))?,
            Op::CreRemoveItem => undefined(s.cre_remove_item(num(a, 0)?, index(a, 1)?))?,
            Op::CreAddItem | Op::CreReplaceItem => {
                let p = arg(a, 1);
                let charges = nums(p.prop("charges"))?;
                let [c1, c2, c3] = charges[..] else {
                    return Err("an item takes exactly three charge counts".to_owned());
                };
                let slots = nums(p.prop("slots"))?
                    .into_iter()
                    .map(|n| usize::try_from(n).map_err(|_| "a negative slot".to_owned()))
                    .collect::<Result<Vec<_>>>()?;
                let placement = ItemPlacement {
                    resref: match p.prop("resref") {
                        Some(Val::Str(r)) => r.clone(),
                        other => {
                            return Err(format!("an item's resref is {}", other.map_or("missing", Val::kind)));
                        }
                    },
                    charges: [c1, c2, c3],
                    flags: match p.prop("flags") {
                        Some(f @ Val::Num(_)) => num(std::slice::from_ref(f), 0)?,
                        None | Some(Val::Undefined) => 0,
                        Some(other) => return Err(format!("an item's flags are {}", other.kind())),
                    },
                    slots,
                    equip: p.prop("equip").is_some_and(Val::truthy),
                    two_handed: p.prop("twoHanded").is_some_and(Val::truthy),
                };
                Val::count(s.cre_put_item(num(a, 0)?, &placement, op == Op::CreReplaceItem)?)
            }
            Op::RemoveItem => undefined(s.remove_item(num(a, 0)?, index(a, 1)?))?,
            Op::ContainerItems => {
                let (first, count) = s.container_items(num(a, 0)?, index(a, 1)?)?;
                Val::Array(vec![Val::count(first), Val::count(count)])
            }
            Op::Validate => Val::Array(s.validate(num(a, 0)?)?.into_iter().map(finding).collect()),
            Op::Commit => Val::Bool(s.commit(num(a, 0)?)?),
            Op::StageBytes => undefined(s.stage_bytes(text(a, 0)?, text(a, 1)?, bytes(a, 2)?.to_vec()))?,
            Op::TlkAppend => Val::int(i64::from(s.tlk_append(bytes(a, 0)?)?)),
            Op::KeyDisable => Val::count(s.key_disable(text(a, 0)?, text(a, 1)?)?),
            Op::StagedCount => Val::count(s.staged_count()),
            Op::ReadText => {
                let path = st.game_dir.join(text(a, 0)?);
                Val::Str(latin1(
                    &std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?,
                ))
            }
            Op::FileExistsInGame => Val::Bool(st.file_exists_in_game(text(a, 0)?)?),
            Op::DialogActions => {
                let d = dlg::read(&s.read(text(a, 0)?, "dlg")?)?;
                Val::Array(d.actions.iter().map(|x| Val::Str(latin1(x))).collect())
            }
            Op::ScriptText => {
                let bytes = s.read(text(a, 0)?, "bcs")?;
                Val::Str(st.decompile(&bytes)?)
            }
            Op::ReplaceScriptBlock => Val::Bool(st.replace_block(text(a, 0)?, text(a, 1)?, text(a, 2)?)?),
            Op::StringMatchesRegexp => {
                let re = st.regex(text(a, 1)?, true)?;
                Val::Bool(re.matches_prefix(text(a, 0)?))
            }
            Op::GlobalReplace => {
                let re = st.regex(text(a, 1)?, boolean(a, 3)?)?;
                Val::Str(weidu::global_replace(text(a, 0)?, &re, text(a, 2)?)?)
            }
            Op::Read2daEntriesNow => Val::Array(
                weidu::read_2da(text(a, 0)?, index(a, 1)?)
                    .into_iter()
                    .map(|row| Val::Array(row.into_iter().map(Val::Str).collect()))
                    .collect(),
            ),
            Op::ReadTra => Val::NumMap(
                weidu::read_tra(text(a, 0)?)?
                    .into_iter()
                    .map(|(n, s)| (n, Val::Str(s)))
                    .collect(),
            ),
            Op::PatchDialogActions
            | Op::PatchScriptText
            | Op::ReplaceEvaluate
            | Op::GameIs
            | Op::EngineIs
            | Op::GameIncludes => return Err("a callback operation reached the plain dispatch".to_owned()),
        })
    }

    fn patch_dialog<F: Clone>(&self, args: &[Val<F>], call: &mut Callback<'_, F>) -> Result<Val<F>> {
        let resref = text(args, 0)?;
        let bytes = self.state.borrow().session.read(resref, "dlg")?;
        let must = arg(args, 2);
        if !must.is_nullish() && !self.state.borrow_mut().contains_any(&bytes, strings(&must)?)? {
            return Ok(Val::Num(0.0));
        }
        let patch = func(args, 1)?;
        let mut d = dlg::read(&bytes)?;
        let mut changed = 0;
        for action in &mut d.actions {
            let before = latin1(action);
            let after = returned_text(call(patch, vec![Val::str(before.clone())])?, "the dialog patch")?;
            if after != before {
                *action = to_latin1(&after)?;
                changed += 1;
            }
        }
        if changed > 0 {
            let out = d.build()?;
            dlg::read(&out)?;
            self.state.borrow_mut().session.stage_bytes(resref, "dlg", out)?;
        }
        Ok(Val::count(changed))
    }

    fn patch_script<F: Clone>(&self, args: &[Val<F>], call: &mut Callback<'_, F>) -> Result<Val<F>> {
        let resref = text(args, 0)?;
        let bytes = self.state.borrow().session.read(resref, "bcs")?;
        let must = arg(args, 2);
        if !must.is_nullish() && !self.state.borrow_mut().contains_any(&bytes, strings(&must)?)? {
            return Ok(Val::Bool(false));
        }
        let before = self.state.borrow_mut().decompile(&bytes)?;
        let after = returned_text(
            call(func(args, 1)?, vec![Val::str(before.clone())])?,
            "the script patch",
        )?;
        if after == before {
            return Ok(Val::Bool(false));
        }
        let mut st = self.state.borrow_mut();
        let out = st.compile(&after)?;
        bcs::read(&out)?;
        st.session.stage_bytes(resref, "bcs", out)?;
        Ok(Val::Bool(true))
    }

    fn replace_evaluate<F: Clone>(&self, args: &[Val<F>], call: &mut Callback<'_, F>) -> Result<Val<F>> {
        let re = self.state.borrow_mut().regex(text(args, 1)?, boolean(args, 2)?)?;
        let callback = func(args, 3)?;
        let mut thrown = None;
        let result = weidu::replace_evaluate(text(args, 0)?, &re, |groups| {
            let groups = groups.into_iter().map(|g| g.map_or(Val::Undefined, Val::Str)).collect();
            match call(callback, vec![Val::Array(groups)]) {
                Ok(Val::Str(s)) => Ok(s),
                Ok(other) => Err(format!("the replacement returned {}", other.kind())),
                Err(e) => {
                    thrown = Some(e);
                    Err("the replacement threw".to_owned())
                }
            }
        });
        if let Some(e) = thrown {
            return Err(e);
        }
        let (out, replaced) = result?;
        Ok(Val::Record(vec![
            ("text".to_owned(), Val::Str(out)),
            ("replaced".to_owned(), Val::count(replaced)),
        ]))
    }

    fn predicate<F: Clone>(args: &[Val<F>], call: &mut Callback<'_, F>, kind: Predicate) -> Result<Val<F>> {
        let exists = func(args, 0)?;
        let names = text(args, 1)?;
        let mut check = |file: &str| -> Result<bool> { Ok(call(exists, vec![Val::str(file)])?.truthy()) };
        game_predicate(kind, names, &mut check, |m| m).map(Val::Bool)
    }
}
