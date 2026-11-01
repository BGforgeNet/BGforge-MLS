//! The engine's host: the members of `crates/core-node/ts/addon.ts` (`NativeCore`, over the `session-ie`
//! session), `mods/host.ts` (`ModHost`, the DLG and BCS text passes over `scripts-ie`) and `mods/lib/weidu-*.ts`
//! (WeiDU's text semantics and game predicates), each implemented to the TypeScript one it stands for.

// A match over an argument's variants names the ones a member accepts and ends in one arm that throws a type error;
// a variant added later lands there, where a run fails loudly rather than miscomputing.
#![expect(clippy::wildcard_enum_match_arm, reason = "one type-error arm per argument")]

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use engine_ie::interp::{Host, Result, Runtime, error};
use engine_ie::value::Value;
use indexmap::IndexMap;
use scripts_ie::bcs::{self, BafCompiler, Engine, Symbols};
use scripts_ie::dlg;
use session_ie::{ItemPlacement, Session};

use host_ie::game::{Predicate, game_predicate};
use host_ie::weidu::{self, StrRegex};

/// The host object indices a program sees: the core binding and the mod host.
pub const NATIVE: usize = 0;
pub const MOD_HOST: usize = 1;

macro_rules! ops {
    ($($name:literal => $op:ident,)*) => {
        #[derive(Debug, Clone, Copy)]
        enum Op { $($op,)* }
        fn op(name: &str) -> Option<Op> {
            match name { $($name => Some(Op::$op),)* _ => None }
        }
    };
}

ops! {
    "addon.NativeCore.list" => List,
    "addon.NativeCore.exists" => Exists,
    "addon.NativeCore.read" => Read,
    "addon.NativeCore.openDoc" => OpenDoc,
    "addon.NativeCore.close" => Close,
    "addon.NativeCore.getInt" => GetInt,
    "addon.NativeCore.getText" => GetText,
    "addon.NativeCore.getInts" => GetInts,
    "addon.NativeCore.setInt" => SetInt,
    "addon.NativeCore.setText" => SetText,
    "addon.NativeCore.setInts" => SetInts,
    "addon.NativeCore.count" => Count,
    "addon.NativeCore.removeAbility" => RemoveAbility,
    "addon.NativeCore.removeEffect" => RemoveEffect,
    "addon.NativeCore.addEffect" => AddEffect,
    "addon.NativeCore.creSlot" => CreSlot,
    "addon.NativeCore.creSetSlot" => CreSetSlot,
    "addon.NativeCore.creRemoveItem" => CreRemoveItem,
    "addon.NativeCore.creAddItem" => CreAddItem,
    "addon.NativeCore.creReplaceItem" => CreReplaceItem,
    "addon.NativeCore.removeItem" => RemoveItem,
    "addon.NativeCore.containerItems" => ContainerItems,
    "addon.NativeCore.validate" => Validate,
    "addon.NativeCore.commit" => Commit,
    "addon.NativeCore.stageBytes" => StageBytes,
    "addon.NativeCore.tlkAppend" => TlkAppend,
    "addon.NativeCore.keyDisable" => KeyDisable,
    "addon.NativeCore.stagedCount" => StagedCount,
    "host.ModHost.component" => Component,
    "host.ModHost.readText" => ReadText,
    "host.ModHost.fileExistsInGame" => FileExistsInGame,
    "host.ModHost.dialogActions" => DialogActions,
    "host.ModHost.patchDialogActions" => PatchDialogActions,
    "host.ModHost.scriptText" => ScriptText,
    "host.ModHost.patchScriptText" => PatchScriptText,
    "host.ModHost.replaceScriptBlock" => ReplaceScriptBlock,
    "weidu-regex.stringMatchesRegexp" => StringMatchesRegexp,
    "weidu-regex.replaceEvaluate" => ReplaceEvaluate,
    "weidu-regex.globalReplace" => GlobalReplace,
    "weidu-text.read2daEntriesNow" => Read2daEntriesNow,
    "weidu-text.readTra" => ReadTra,
    "weidu-game.gameIs" => GameIs,
    "weidu-game.engineIs" => EngineIs,
    "weidu-game.gameIncludes" => GameIncludes,
}

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

fn num(args: &[Value], i: usize) -> Result<i64> {
    match arg(args, i) {
        Value::Num(n) => Ok(n),
        other => Err(error(format!("argument {i}: expected a number, got {}", other.kind()))),
    }
}

fn index(args: &[Value], i: usize) -> Result<usize> {
    usize::try_from(num(args, i)?).map_err(|_| error(format!("argument {i}: a negative index")))
}

fn u32_arg(args: &[Value], i: usize) -> Result<u32> {
    u32::try_from(num(args, i)?).map_err(|_| error(format!("argument {i}: out of range")))
}

fn text(args: &[Value], i: usize) -> Result<Rc<str>> {
    match arg(args, i) {
        Value::Str(s) => Ok(s),
        other => Err(error(format!("argument {i}: expected a string, got {}", other.kind()))),
    }
}

fn boolean(args: &[Value], i: usize) -> Result<bool> {
    match arg(args, i) {
        Value::Bool(b) => Ok(b),
        other => Err(error(format!("argument {i}: expected a boolean, got {}", other.kind()))),
    }
}

fn bytes(args: &[Value], i: usize) -> Result<Rc<[u8]>> {
    match arg(args, i) {
        Value::Bytes(b) => Ok(b),
        other => Err(error(format!("argument {i}: expected bytes, got {}", other.kind()))),
    }
}

fn strings(value: &Value) -> Result<Vec<String>> {
    match value {
        Value::Array(items) => items
            .borrow()
            .iter()
            .map(|v| match v {
                Value::Str(s) => Ok(s.to_string()),
                other => Err(error(format!("expected strings, got {}", other.kind()))),
            })
            .collect(),
        other => Err(error(format!("expected an array of strings, got {}", other.kind()))),
    }
}

fn nums(value: &Value) -> Result<Vec<i64>> {
    match value {
        Value::Array(items) => items
            .borrow()
            .iter()
            .map(|v| match v {
                Value::Num(n) => Ok(*n),
                other => Err(error(format!("expected numbers, got {}", other.kind()))),
            })
            .collect(),
        other => Err(error(format!("expected an array of numbers, got {}", other.kind()))),
    }
}

fn prop(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(r) => r.borrow().get(name).cloned().unwrap_or(Value::Undefined),
        Value::Bytes(_)
        | Value::Undefined
        | Value::Null
        | Value::Bool(_)
        | Value::Num(_)
        | Value::Str(_)
        | Value::Array(_)
        | Value::Map(_)
        | Value::Set(_)
        | Value::Object(_)
        | Value::Func(_)
        | Value::Host(_)
        | Value::Error(_) => Value::Undefined,
    }
}

fn number(n: usize) -> Value {
    Value::Num(i64::try_from(n).unwrap_or(i64::MAX))
}

/// One byte per character, as the TypeScript side reads a file's text.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn to_latin1(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).map_err(|_| error(format!("{c:?} is not a single byte"))))
        .collect()
}

fn ascii_lower(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(u8::to_ascii_lowercase).collect()
}

fn contains_any(bytes: &[u8], needles: &[String]) -> bool {
    let folded = ascii_lower(bytes);
    needles.iter().any(|n| {
        let n = ascii_lower(n.as_bytes());
        n.is_empty() || folded.windows(n.len()).any(|w| w == n.as_slice())
    })
}

fn finding(f: session_ie::Finding) -> Value {
    let mut r = IndexMap::new();
    r.insert(Rc::from("severity"), Value::str(&f.severity));
    r.insert(Rc::from("code"), Value::str(&f.code));
    r.insert(Rc::from("path"), f.path.map_or(Value::Null, |p| Value::str(&p)));
    r.insert(Rc::from("message"), Value::str(&f.message));
    Value::record(r)
}

/// The install's script tables, loaded on the first script pass. The BG-family script conventions: the engine
/// the TypeScript host derives from the install's identity is the same for every BG-family install.
struct Scripts {
    compiler: BafCompiler,
}

pub struct ModHost {
    pub session: Session,
    game_dir: PathBuf,
    component: i64,
    ops: Vec<Op>,
    names: Vec<String>,
    regexes: HashMap<(String, bool), Rc<StrRegex>>,
    scripts: Option<Scripts>,
    trace: bool,
}

impl ModHost {
    /// A host for a program whose host members are `names`; refuses a member it does not implement.
    ///
    /// # Errors
    /// The first host member the program reaches that this host has no implementation for.
    pub fn new(session: Session, component: i64, names: &[String], trace: bool) -> std::result::Result<Self, String> {
        let ops = names
            .iter()
            .map(|n| op(n).ok_or_else(|| format!("the engine's host has no implementation of {n}")))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Self {
            game_dir: session.game_dir().to_path_buf(),
            session,
            component,
            ops,
            names: names.to_vec(),
            regexes: HashMap::new(),
            scripts: None,
            trace,
        })
    }

    fn regex(&mut self, pattern: &str, fold: bool) -> Result<Rc<StrRegex>> {
        if let Some(r) = self.regexes.get(&(pattern.to_owned(), fold)) {
            return Ok(r.clone());
        }
        let r = Rc::new(StrRegex::new(pattern, fold).map_err(error)?);
        self.regexes.insert((pattern.to_owned(), fold), r.clone());
        Ok(r)
    }

    fn scripts(&mut self) -> Result<&mut Scripts> {
        if self.scripts.is_none() {
            let mut tables = Vec::new();
            for name in self.session.list("ids").map_err(error)? {
                let bytes = self.session.read(&name, "ids").map_err(error)?;
                tables.push((name, bytes));
            }
            self.scripts = Some(Scripts {
                compiler: BafCompiler::new(Symbols::from_tables(tables), Engine::Bg),
            });
        }
        self.scripts
            .as_mut()
            .ok_or_else(|| error("the script tables did not load"))
    }

    fn file_exists_in_game(&self, file: &str) -> Result<bool> {
        if let Some((name, ext)) = file.rsplit_once('.')
            && !name.is_empty()
            && session_ie::type_of(ext).is_ok()
        {
            return self.session.exists(name, ext).map_err(error);
        }
        // A file of no resource type is looked for as a loose file in override, as WeiDU does.
        let override_dir = self.game_dir.join("override");
        let unreadable = |e: std::io::Error| error(format!("{}: {e}", override_dir.display()));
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

    fn decompile(&mut self, bytes: &[u8]) -> Result<String> {
        let script = bcs::read(bytes).map_err(error)?;
        let scripts = self.scripts()?;
        Ok(bcs::decompile(
            &script,
            scripts.compiler.symbols(),
            scripts.compiler.engine(),
        ))
    }

    fn compile(&mut self, source: &str) -> Result<Vec<u8>> {
        let src = to_latin1(source)?;
        self.scripts()?.compiler.compile(&src).map_err(error)
    }

    fn patch_dialog(&mut self, args: &[Value], rt: &Runtime<'_>) -> Result<Value> {
        let resref = text(args, 1)?;
        let bytes = self.session.read(&resref, "dlg").map_err(error)?;
        let must = arg(args, 3);
        if !must.is_nullish() && !contains_any(&bytes, &strings(&must)?) {
            return Ok(Value::Num(0));
        }
        let patch = arg(args, 2);
        let mut d = dlg::read(&bytes).map_err(error)?;
        let mut changed = 0;
        for action in &mut d.actions {
            let before = latin1(action);
            let after = match rt.call_value(&patch, vec![Value::str(&before)], self)? {
                Value::Str(s) => s,
                other => return Err(error(format!("the dialog patch returned {}", other.kind()))),
            };
            if *after != *before {
                *action = to_latin1(&after)?;
                changed += 1;
            }
        }
        if changed > 0 {
            let out = d.build().map_err(error)?;
            dlg::read(&out).map_err(error)?;
            self.session.stage_bytes(&resref, "dlg", out).map_err(error)?;
        }
        Ok(number(changed))
    }

    fn patch_script(&mut self, args: &[Value], rt: &Runtime<'_>) -> Result<Value> {
        let resref = text(args, 1)?;
        let bytes = self.session.read(&resref, "bcs").map_err(error)?;
        let must = arg(args, 3);
        if !must.is_nullish() && !contains_any(&bytes, &strings(&must)?) {
            return Ok(Value::Bool(false));
        }
        let before = self.decompile(&bytes)?;
        let after = match rt.call_value(&arg(args, 2), vec![Value::str(&before)], self)? {
            Value::Str(s) => s,
            other => return Err(error(format!("the script patch returned {}", other.kind()))),
        };
        if *after == *before {
            return Ok(Value::Bool(false));
        }
        let out = self.compile(&after)?;
        bcs::read(&out).map_err(error)?;
        self.session.stage_bytes(&resref, "bcs", out).map_err(error)?;
        Ok(Value::Bool(true))
    }

    /// `REPLACE_BCS_BLOCK CASE_INSENSITIVE`, as `mods/host.ts` does it.
    fn replace_block(&mut self, args: &[Value]) -> Result<Value> {
        let resref = text(args, 1)?;
        let body = |host: &mut Self, baf: &str| -> Result<Vec<u8>> {
            let compiled = host.compile(baf)?;
            // Between the opening SC line and the closing one, without the line end before SC, as WeiDU cuts it.
            let start = compiled.iter().position(|&b| b == b'\n').map_or(0, |p| p + 1);
            let end = compiled
                .iter()
                .rposition(|&b| b == b'S')
                .map_or(0, |p| p.saturating_sub(1));
            Ok(compiled.get(start..end.max(start)).unwrap_or(&[]).to_vec())
        };
        let find = body(self, &text(args, 2)?)?;
        let replace = body(self, &text(args, 3)?)?;
        if find.is_empty() {
            return Err(error(format!("{resref}.bcs: the block to replace compiles to nothing")));
        }
        let original = self.session.read(&resref, "bcs").map_err(error)?;
        let folded = ascii_lower(&original);
        let needle = ascii_lower(&find);
        let mut out = Vec::with_capacity(original.len());
        let mut from = 0;
        let mut at = 0;
        let mut hits = 0;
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
            return Ok(Value::Bool(false));
        }
        out.extend_from_slice(&original[from..]);
        bcs::read(&out).map_err(error)?;
        self.session.stage_bytes(&resref, "bcs", out).map_err(error)?;
        Ok(Value::Bool(true))
    }

    fn predicate(&mut self, args: &[Value], rt: &Runtime<'_>, kind: Predicate) -> Result<Value> {
        let exists = arg(args, 0);
        let names = text(args, 1)?;
        let mut check =
            |file: &str| -> Result<bool> { Ok(rt.call_value(&exists, vec![Value::str(file)], self)?.truthy()) };
        game_predicate(kind, &names, &mut check, error).map(Value::Bool)
    }
}

impl Host for ModHost {
    #[expect(clippy::too_many_lines, reason = "one arm per host member, each a line or two")]
    fn call(&mut self, function: usize, args: Vec<Value>, rt: &Runtime<'_>) -> Result<Value> {
        let op = *self
            .ops
            .get(function)
            .ok_or_else(|| error("an unknown host function"))?;
        if self.trace {
            let shown: Vec<String> = args.iter().skip(1).take(4).map(ToString::to_string).collect();
            eprintln!("host {} {}", self.names[function], shown.join(" "));
        }
        let a = &args;
        let s = &mut self.session;
        Ok(match op {
            Op::List => Value::array(
                s.list(&text(a, 1)?)
                    .map_err(error)?
                    .iter()
                    .map(|n| Value::str(n))
                    .collect(),
            ),
            Op::Exists => Value::Bool(s.exists(&text(a, 1)?, &text(a, 2)?).map_err(error)?),
            Op::Read => Value::Bytes(Rc::from(s.read(&text(a, 1)?, &text(a, 2)?).map_err(error)?)),
            Op::OpenDoc => Value::Num(s.open_doc(&text(a, 1)?, &text(a, 2)?).map_err(error)?),
            Op::Close => {
                s.close(num(a, 1)?).map_err(error)?;
                Value::Undefined
            }
            Op::GetInt => Value::Num(
                s.get_int(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?)
                    .map_err(error)?,
            ),
            Op::GetText => Value::str(
                &s.get_text(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?)
                    .map_err(error)?,
            ),
            Op::GetInts => Value::array(
                s.get_ints(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?)
                    .map_err(error)?
                    .into_iter()
                    .map(Value::Num)
                    .collect(),
            ),
            Op::SetInt => {
                let v = session_ie::Value::Int(num(a, 5)?);
                s.set(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?, &v)
                    .map_err(error)?;
                Value::Undefined
            }
            Op::SetText => {
                let v = session_ie::Value::Chars(text(a, 5)?.as_bytes().to_vec());
                s.set(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?, &v)
                    .map_err(error)?;
                Value::Undefined
            }
            Op::SetInts => {
                let v = session_ie::Value::Ints(nums(&arg(a, 5))?);
                s.set(num(a, 1)?, u32_arg(a, 2)?, u32_arg(a, 3)?, &text(a, 4)?, &v)
                    .map_err(error)?;
                Value::Undefined
            }
            Op::Count => Value::Num(i64::from(s.count(num(a, 1)?, u32_arg(a, 2)?).map_err(error)?)),
            Op::RemoveAbility => {
                s.remove_ability(num(a, 1)?, index(a, 2)?).map_err(error)?;
                Value::Undefined
            }
            Op::RemoveEffect => {
                s.remove_effect(num(a, 1)?, index(a, 2)?).map_err(error)?;
                Value::Undefined
            }
            Op::AddEffect => {
                let ability = match arg(a, 2) {
                    Value::Undefined => None,
                    _ => Some(index(a, 2)?),
                };
                number(s.add_effect(num(a, 1)?, ability).map_err(error)?)
            }
            Op::CreSlot => Value::Num(s.cre_slot(num(a, 1)?, index(a, 2)?).map_err(error)?),
            Op::CreSetSlot => {
                s.cre_set_slot(num(a, 1)?, index(a, 2)?, num(a, 3)?).map_err(error)?;
                Value::Undefined
            }
            Op::CreRemoveItem => {
                s.cre_remove_item(num(a, 1)?, index(a, 2)?).map_err(error)?;
                Value::Undefined
            }
            Op::CreAddItem | Op::CreReplaceItem => {
                let p = arg(a, 2);
                let charges = nums(&prop(&p, "charges"))?;
                let [c1, c2, c3] = charges[..] else {
                    return Err(error("an item takes exactly three charge counts"));
                };
                let slots = nums(&prop(&p, "slots"))?
                    .into_iter()
                    .map(|n| usize::try_from(n).map_err(|_| error("a negative slot")))
                    .collect::<Result<Vec<_>>>()?;
                let placement = ItemPlacement {
                    resref: match prop(&p, "resref") {
                        Value::Str(r) => r.to_string(),
                        other => return Err(error(format!("an item's resref is {}", other.kind()))),
                    },
                    charges: [c1, c2, c3],
                    flags: match prop(&p, "flags") {
                        Value::Num(n) => n,
                        Value::Undefined => 0,
                        other => return Err(error(format!("an item's flags are {}", other.kind()))),
                    },
                    slots,
                    equip: prop(&p, "equip").truthy(),
                    two_handed: prop(&p, "twoHanded").truthy(),
                };
                number(
                    s.cre_put_item(num(a, 1)?, &placement, matches!(op, Op::CreReplaceItem))
                        .map_err(error)?,
                )
            }
            Op::RemoveItem => {
                s.remove_item(num(a, 1)?, index(a, 2)?).map_err(error)?;
                Value::Undefined
            }
            Op::ContainerItems => {
                let (first, count) = s.container_items(num(a, 1)?, index(a, 2)?).map_err(error)?;
                Value::array(vec![number(first), number(count)])
            }
            Op::Validate => Value::array(
                s.validate(num(a, 1)?)
                    .map_err(error)?
                    .into_iter()
                    .map(finding)
                    .collect(),
            ),
            Op::Commit => Value::Bool(s.commit(num(a, 1)?).map_err(error)?),
            Op::StageBytes => {
                s.stage_bytes(&text(a, 1)?, &text(a, 2)?, bytes(a, 3)?.to_vec())
                    .map_err(error)?;
                Value::Undefined
            }
            Op::TlkAppend => Value::Num(i64::from(s.tlk_append(&bytes(a, 1)?).map_err(error)?)),
            Op::KeyDisable => number(s.key_disable(&text(a, 1)?, &text(a, 2)?).map_err(error)?),
            Op::StagedCount => number(s.staged_count()),
            Op::Component => Value::Num(self.component),
            Op::ReadText => {
                let path = self.game_dir.join(&*text(a, 1)?);
                Value::str(&latin1(
                    &std::fs::read(&path).map_err(|e| error(format!("{}: {e}", path.display())))?,
                ))
            }
            Op::FileExistsInGame => Value::Bool(self.file_exists_in_game(&text(a, 1)?)?),
            Op::DialogActions => {
                let d = dlg::read(&self.session.read(&text(a, 1)?, "dlg").map_err(error)?).map_err(error)?;
                Value::array(d.actions.iter().map(|x| Value::str(&latin1(x))).collect())
            }
            Op::PatchDialogActions => self.patch_dialog(a, rt)?,
            Op::ScriptText => {
                let bytes = self.session.read(&text(a, 1)?, "bcs").map_err(error)?;
                Value::str(&self.decompile(&bytes)?)
            }
            Op::PatchScriptText => self.patch_script(a, rt)?,
            Op::ReplaceScriptBlock => self.replace_block(a)?,
            Op::StringMatchesRegexp => {
                let re = self.regex(&text(a, 1)?, true)?;
                Value::Bool(re.matches_prefix(&text(a, 0)?))
            }
            Op::GlobalReplace => {
                let re = self.regex(&text(a, 1)?, boolean(a, 3)?)?;
                Value::str(&weidu::global_replace(&text(a, 0)?, &re, &text(a, 2)?).map_err(error)?)
            }
            Op::ReplaceEvaluate => {
                let re = self.regex(&text(a, 1)?, boolean(a, 2)?)?;
                let callback = arg(a, 3);
                let mut thrown = None;
                let result = weidu::replace_evaluate(&text(a, 0)?, &re, |groups| {
                    let groups = groups
                        .into_iter()
                        .map(|g| g.map_or(Value::Undefined, |s| Value::str(&s)))
                        .collect();
                    match rt.call_value(&callback, vec![Value::array(groups)], self) {
                        Ok(Value::Str(s)) => Ok(s.to_string()),
                        Ok(other) => Err(format!("the replacement returned {}", other.kind())),
                        Err(t) => {
                            thrown = Some(t);
                            Err("the replacement threw".to_owned())
                        }
                    }
                });
                if let Some(t) = thrown {
                    return Err(t);
                }
                let (out, replaced) = result.map_err(error)?;
                let mut r = IndexMap::new();
                r.insert(Rc::from("text"), Value::str(&out));
                r.insert(Rc::from("replaced"), number(replaced));
                Value::record(r)
            }
            Op::Read2daEntriesNow => Value::array(
                weidu::read_2da(&text(a, 0)?, index(a, 1)?)
                    .into_iter()
                    .map(|row| Value::array(row.iter().map(|t| Value::str(t)).collect()))
                    .collect(),
            ),
            Op::ReadTra => {
                let mut map = IndexMap::new();
                for (n, s) in weidu::read_tra(&text(a, 0)?).map_err(error)? {
                    map.insert(engine_ie::value::Key::Num(n), Value::str(&s));
                }
                Value::Map(Rc::new(std::cell::RefCell::new(map)))
            }
            Op::GameIs => self.predicate(a, rt, Predicate::GameIs)?,
            Op::EngineIs => self.predicate(a, rt, Predicate::EngineIs)?,
            Op::GameIncludes => self.predicate(a, rt, Predicate::GameIncludes)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use engine_ie::front::compile;

    use super::op;

    /// Both mods compile against the repository's API and host modules, and every host member they reach has an
    /// implementation here, so neither fails at `ModHost::new` on a real install.
    #[test]
    fn both_mods_compile_and_reach_only_implemented_host_members() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for script in ["mods/bench2/main.ts", "mods/ua/main.ts"] {
            let program = compile(crate::inputs(&repo.join(script)).unwrap()).unwrap_or_else(|ds| {
                panic!(
                    "{script}: {}",
                    ds.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
                )
            });
            let missing: Vec<&String> = program.host.iter().filter(|n| op(n).is_none()).collect();
            assert!(missing.is_empty(), "{script}: no implementation of {missing:?}");
            assert!(!program.host.is_empty(), "{script} reaches no host member");
        }
    }
}
