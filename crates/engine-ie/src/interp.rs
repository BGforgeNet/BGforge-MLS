//! A tree-walking interpreter over the IR. A thrown value travels as the `Err` of every evaluation; `break`,
//! `continue` and `return` as a statement's completion. Host calls go through [`Host`], which can call back into
//! script closures (a text pass takes one).

// A match over a value's variants names the ones an operation accepts and ends in one arm that throws a type error
// or passes the value through; a variant added later lands there, where a run fails loudly rather than miscomputing.
#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "one type-error or pass-through arm per operation"
)]

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use indexmap::{IndexMap, IndexSet};

use crate::ir::{BinOp, Builtin, Expr, Item, Part, Pattern, Program, Stmt, Target, UnOp, Var};
use crate::value::{Closure, Frame, Object, Value};

/// A thrown value.
pub type Thrown = Value;
pub type Result<T> = std::result::Result<T, Thrown>;

/// A runtime failure the program did not throw itself, as the `Error` it surfaces as.
#[must_use]
pub fn error(message: impl AsRef<str>) -> Thrown {
    Value::Error(Rc::from(message.as_ref()))
}

/// What the engine's host provides: the functions the program declares as host-implemented.
pub trait Host {
    /// Calls host function `function` (an index into [`Program::host`]); a callback a host function takes is
    /// called through `rt`.
    ///
    /// # Errors
    /// What the host function throws.
    fn call(&mut self, function: usize, args: Vec<Value>, rt: &Runtime<'_>) -> Result<Value>;
}

enum Flow {
    Normal,
    Break,
    Continue,
    Return(Value),
}

/// A program being run: its code and its module globals.
#[derive(Debug)]
pub struct Runtime<'p> {
    pub program: &'p Program,
    globals: RefCell<Vec<Value>>,
}

fn num(value: &Value) -> Result<i64> {
    match value {
        Value::Num(n) => Ok(*n),
        other => Err(error(format!("expected a number, got {}", other.kind()))),
    }
}

fn string(value: &Value) -> Result<Rc<str>> {
    match value {
        Value::Str(s) => Ok(s.clone()),
        other => Err(error(format!("expected a string, got {}", other.kind()))),
    }
}

fn array(value: &Value) -> Result<Rc<RefCell<Vec<Value>>>> {
    match value {
        Value::Array(a) => Ok(a.clone()),
        other => Err(error(format!("expected an array, got {}", other.kind()))),
    }
}

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

/// The values a `for`-`of` or a spread visits: array elements, `Set` members, `Map` entries as `[key, value]`.
fn iterate(value: &Value) -> Result<Vec<Value>> {
    match value {
        Value::Array(a) => Ok(a.borrow().clone()),
        Value::Set(s) => Ok(s.borrow().iter().map(Value::from_key).collect()),
        Value::Map(m) => Ok(m
            .borrow()
            .iter()
            .map(|(k, v)| Value::array(vec![Value::from_key(k), v.clone()]))
            .collect()),
        other => Err(error(format!("{} is not iterable", other.kind()))),
    }
}

/// JavaScript `String.prototype.slice` over characters (the mods' text is one character per byte).
fn slice_bounds(len: usize, start: &Value, end: &Value) -> Result<(usize, usize)> {
    let clamp = |v: &Value, default: usize| -> Result<usize> {
        match v {
            Value::Undefined => Ok(default),
            other => {
                let n = num(other)?;
                let len = i64::try_from(len).unwrap_or(i64::MAX);
                let at = if n < 0 { (len + n).max(0) } else { n.min(len) };
                Ok(usize::try_from(at).unwrap_or(0))
            }
        }
    };
    let (s, e) = (clamp(start, 0)?, clamp(end, len)?);
    Ok((s, e.max(s)))
}

impl<'p> Runtime<'p> {
    /// Runs the module initialization.
    ///
    /// # Errors
    /// What the initialization throws.
    pub fn new(program: &'p Program, host: &mut dyn Host) -> Result<Self> {
        let rt = Self {
            program,
            globals: RefCell::new(vec![Value::Undefined; program.globals as usize]),
        };
        rt.call(program.init, Value::Undefined, None, Vec::new(), host)?;
        Ok(rt)
    }

    /// Calls the program's entry point.
    ///
    /// # Errors
    /// What the program throws.
    pub fn run(&self, args: Vec<Value>, host: &mut dyn Host) -> Result<Value> {
        self.call(self.program.entry, Value::Undefined, None, args, host)
    }

    /// A new instance of a class, constructed with `args`, as `new` does.
    ///
    /// # Errors
    /// What the constructor throws.
    pub fn instantiate(&self, class: usize, args: Vec<Value>, host: &mut dyn Host) -> Result<Value> {
        let c = &self.program.classes[class];
        let object = Value::Object(Rc::new(Object {
            class,
            fields: RefCell::new(vec![Value::Undefined; c.field_count as usize]),
        }));
        self.construct(class, &object, args, host)?;
        Ok(object)
    }

    /// Calls a function value with arguments.
    ///
    /// # Errors
    /// A value that is not a function, or what the function throws.
    pub fn call_value(&self, callee: &Value, args: Vec<Value>, host: &mut dyn Host) -> Result<Value> {
        match callee {
            Value::Func(closure) => self.call(closure.function, closure.this.clone(), closure.env.clone(), args, host),
            other => Err(error(format!("{} is not a function", other.kind()))),
        }
    }

    fn call(
        &self,
        function: usize,
        this: Value,
        env: Option<Rc<Frame>>,
        args: Vec<Value>,
        host: &mut dyn Host,
    ) -> Result<Value> {
        let f = &self.program.functions[function];
        let frame = Rc::new(Frame {
            slots: RefCell::new(vec![Value::Undefined; f.slots as usize]),
            parent: env,
            this,
        });
        for (i, pattern) in f.params.iter().enumerate() {
            let mut value = arg(&args, i);
            if matches!(value, Value::Undefined)
                && let Some(Some(default)) = f.defaults.get(i)
            {
                value = self.eval(default, &frame, host)?;
            }
            self.bind(pattern, value, &frame)?;
        }
        match self.block(&f.body, &frame, host)? {
            Flow::Return(v) => Ok(v),
            Flow::Normal | Flow::Break | Flow::Continue => Ok(Value::Undefined),
        }
    }

    fn construct(&self, class: usize, object: &Value, args: Vec<Value>, host: &mut dyn Host) -> Result<()> {
        let c = &self.program.classes[class];
        if let Some(constructor) = c.constructor {
            if let Some(init) = c.initializers {
                self.call(init, object.clone(), None, Vec::new(), host)?;
            }
            self.call(constructor, object.clone(), None, args, host)?;
            return Ok(());
        }
        if let Some(parent) = c.parent {
            self.construct(parent, object, args, host)?;
        }
        if let Some(init) = c.initializers {
            self.call(init, object.clone(), None, Vec::new(), host)?;
        }
        Ok(())
    }

    fn frame_at(frame: &Rc<Frame>, depth: u32) -> Result<Rc<Frame>> {
        let mut at = frame.clone();
        for _ in 0..depth {
            at = at
                .parent
                .clone()
                .ok_or_else(|| error("a closure reached past its outermost frame"))?;
        }
        Ok(at)
    }

    fn read(&self, var: Var, frame: &Rc<Frame>) -> Result<Value> {
        Ok(match var {
            Var::Local(slot) => frame.slots.borrow()[slot as usize].clone(),
            Var::Outer { depth, slot } => Self::frame_at(frame, depth)?.slots.borrow()[slot as usize].clone(),
            Var::Global(slot) => self.globals.borrow()[slot as usize].clone(),
        })
    }

    fn write(&self, var: Var, value: Value, frame: &Rc<Frame>) -> Result<()> {
        match var {
            Var::Local(slot) => frame.slots.borrow_mut()[slot as usize] = value,
            Var::Outer { depth, slot } => Self::frame_at(frame, depth)?.slots.borrow_mut()[slot as usize] = value,
            Var::Global(slot) => self.globals.borrow_mut()[slot as usize] = value,
        }
        Ok(())
    }

    fn bind(&self, pattern: &Pattern, value: Value, frame: &Rc<Frame>) -> Result<()> {
        match pattern {
            Pattern::Slot(slot) => {
                frame.slots.borrow_mut()[*slot as usize] = value;
                Ok(())
            }
            Pattern::Array(items) => {
                let values = array(&value)?.borrow().clone();
                for (i, item) in items.iter().enumerate() {
                    if let Some(p) = item {
                        self.bind(p, values.get(i).cloned().unwrap_or(Value::Undefined), frame)?;
                    }
                }
                Ok(())
            }
            Pattern::Record(fields) => {
                for (name, p) in fields {
                    let v = match &value {
                        Value::Record(r) => r.borrow().get(name).cloned().unwrap_or(Value::Undefined),
                        other => return Err(error(format!("cannot destructure {}", other.kind()))),
                    };
                    self.bind(p, v, frame)?;
                }
                Ok(())
            }
        }
    }

    fn block(&self, stmts: &[Stmt], frame: &Rc<Frame>, host: &mut dyn Host) -> Result<Flow> {
        for stmt in stmts {
            match self.stmt(stmt, frame, host)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
    }

    fn stmt(&self, stmt: &Stmt, frame: &Rc<Frame>, host: &mut dyn Host) -> Result<Flow> {
        match stmt {
            Stmt::Expr(e) => {
                self.eval(e, frame, host)?;
                Ok(Flow::Normal)
            }
            Stmt::Let { pattern, value } => {
                let v = self.eval(value, frame, host)?;
                self.bind(pattern, v, frame)?;
                Ok(Flow::Normal)
            }
            Stmt::If { cond, then, otherwise } => {
                if self.eval(cond, frame, host)?.truthy() {
                    self.block(then, frame, host)
                } else {
                    self.block(otherwise, frame, host)
                }
            }
            Stmt::Loop { cond, body, update } => {
                loop {
                    if let Some(c) = cond
                        && !self.eval(c, frame, host)?.truthy()
                    {
                        break;
                    }
                    match self.block(body, frame, host)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal | Flow::Continue => {}
                    }
                    if let Some(u) = update {
                        self.eval(u, frame, host)?;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::ForOf {
                pattern,
                iterable,
                body,
            } => {
                let items = iterate(&self.eval(iterable, frame, host)?)?;
                for item in items {
                    self.bind(pattern, item, frame)?;
                    match self.block(body, frame, host)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal | Flow::Continue => {}
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Break => Ok(Flow::Break),
            Stmt::Continue => Ok(Flow::Continue),
            Stmt::Return(e) => Ok(Flow::Return(match e {
                Some(e) => self.eval(e, frame, host)?,
                None => Value::Undefined,
            })),
            Stmt::Throw(e) => Err(self.eval(e, frame, host)?),
            Stmt::Try { body, catch, finally } => {
                let mut outcome = self.block(body, frame, host);
                if let (Err(thrown), Some((pattern, handler))) = (&outcome, catch) {
                    if let Some(p) = pattern {
                        self.bind(p, thrown.clone(), frame)?;
                    }
                    outcome = self.block(handler, frame, host);
                }
                if let Some(f) = finally {
                    match self.block(f, frame, host)? {
                        Flow::Normal => {}
                        other => return Ok(other),
                    }
                }
                outcome
            }
            Stmt::Switch { discriminant, cases } => {
                let value = self.eval(discriminant, frame, host)?;
                let mut matched = None;
                for (i, (test, _)) in cases.iter().enumerate() {
                    if let Some(t) = test
                        && self.eval(t, frame, host)?.strict_equals(&value)
                    {
                        matched = Some(i);
                        break;
                    }
                }
                let start = matched.or_else(|| cases.iter().position(|(t, _)| t.is_none()));
                if let Some(start) = start {
                    for (_, body) in &cases[start..] {
                        match self.block(body, frame, host)? {
                            Flow::Normal => {}
                            Flow::Break => break,
                            other => return Ok(other),
                        }
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Block(stmts) => self.block(stmts, frame, host),
        }
    }

    fn eval_all(&self, exprs: &[Expr], frame: &Rc<Frame>, host: &mut dyn Host) -> Result<Vec<Value>> {
        exprs.iter().map(|e| self.eval(e, frame, host)).collect()
    }

    fn field(object: &Value, slot: u32) -> Result<Value> {
        match object {
            Value::Object(o) => Ok(o.fields.borrow()[slot as usize].clone()),
            other => Err(error(format!("cannot read a field of {}", other.kind()))),
        }
    }

    fn prop(object: &Value, name: &str) -> Result<Value> {
        match object {
            Value::Record(r) => Ok(r.borrow().get(name).cloned().unwrap_or(Value::Undefined)),
            other => Err(error(format!("cannot read {name} of {}", other.kind()))),
        }
    }

    fn index(object: &Value, index: &Value) -> Result<Value> {
        match (object, index) {
            (Value::Array(a), Value::Num(i)) => Ok(usize::try_from(*i)
                .ok()
                .and_then(|i| a.borrow().get(i).cloned())
                .unwrap_or(Value::Undefined)),
            (Value::Record(r), Value::Str(k)) => Ok(r.borrow().get(k).cloned().unwrap_or(Value::Undefined)),
            (o, i) => Err(error(format!("cannot index {} by {}", o.kind(), i.kind()))),
        }
    }

    fn assign(&self, target: &Target, value: Value, frame: &Rc<Frame>, host: &mut dyn Host) -> Result<()> {
        match target {
            Target::Var(v) => self.write(*v, value, frame),
            Target::Field { object, slot } => match self.eval(object, frame, host)? {
                Value::Object(o) => {
                    o.fields.borrow_mut()[*slot as usize] = value;
                    Ok(())
                }
                other => Err(error(format!("cannot set a field of {}", other.kind()))),
            },
            Target::Prop { object, name } => match self.eval(object, frame, host)? {
                Value::Record(r) => {
                    r.borrow_mut().insert(name.clone(), value);
                    Ok(())
                }
                other => Err(error(format!("cannot set {name} of {}", other.kind()))),
            },
            Target::Index { object, index } => {
                let (o, i) = (self.eval(object, frame, host)?, self.eval(index, frame, host)?);
                match (&o, &i) {
                    (Value::Array(a), Value::Num(n)) => {
                        let n = usize::try_from(*n).map_err(|_| error("a negative array index"))?;
                        let mut items = a.borrow_mut();
                        if n >= items.len() {
                            items.resize(n + 1, Value::Undefined);
                        }
                        items[n] = value;
                        Ok(())
                    }
                    (Value::Record(r), Value::Str(k)) => {
                        r.borrow_mut().insert(k.clone(), value);
                        Ok(())
                    }
                    _ => Err(error(format!("cannot set an element of {} by {}", o.kind(), i.kind()))),
                }
            }
            Target::Setter { function, object } => {
                let this = self.eval(object, frame, host)?;
                self.call(*function, this, None, vec![value], host)?;
                Ok(())
            }
        }
    }

    fn read_target(&self, target: &Target, frame: &Rc<Frame>, host: &mut dyn Host) -> Result<Value> {
        match target {
            Target::Var(v) => self.read(*v, frame),
            Target::Field { object, slot } => Self::field(&self.eval(object, frame, host)?, *slot),
            Target::Prop { object, name } => Self::prop(&self.eval(object, frame, host)?, name),
            Target::Index { object, index } => {
                let (o, i) = (self.eval(object, frame, host)?, self.eval(index, frame, host)?);
                Self::index(&o, &i)
            }
            Target::Setter { .. } => Err(error("an update of a setter-only property")),
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm per IR expression form, each short")]
    fn eval(&self, expr: &Expr, frame: &Rc<Frame>, host: &mut dyn Host) -> Result<Value> {
        Ok(match expr {
            Expr::Const(v) => v.clone(),
            Expr::Var(v) => self.read(*v, frame)?,
            Expr::This => frame.this.clone(),
            Expr::Field { object, slot } => Self::field(&self.eval(object, frame, host)?, *slot)?,
            Expr::Prop { object, name } => Self::prop(&self.eval(object, frame, host)?, name)?,
            Expr::Index { object, index } => {
                let (o, i) = (self.eval(object, frame, host)?, self.eval(index, frame, host)?);
                Self::index(&o, &i)?
            }
            Expr::Call { function, this, args } => {
                let this = match this {
                    Some(t) => self.eval(t, frame, host)?,
                    None => Value::Undefined,
                };
                let args = self.eval_all(args, frame, host)?;
                self.call(*function, this, None, args, host)?
            }
            Expr::CallValue { callee, args } => {
                let callee = self.eval(callee, frame, host)?;
                let args = self.eval_all(args, frame, host)?;
                self.call_value(&callee, args, host)?
            }
            Expr::New { class, args } => {
                let args = self.eval_all(args, frame, host)?;
                let c = &self.program.classes[*class];
                let object = Value::Object(Rc::new(Object {
                    class: *class,
                    fields: RefCell::new(vec![Value::Undefined; c.field_count as usize]),
                }));
                self.construct(*class, &object, args, host)?;
                object
            }
            Expr::Closure { function, arrow } => Value::Func(Rc::new(Closure {
                function: *function,
                env: Some(frame.clone()),
                this: if *arrow { frame.this.clone() } else { Value::Undefined },
            })),
            Expr::Builtin { op, args } => {
                let args = self.eval_all(args, frame, host)?;
                self.builtin(*op, args, host)?
            }
            Expr::Host { function, args } => {
                let args = self.eval_all(args, frame, host)?;
                host.call(*function, args, self).map_err(|thrown| match thrown {
                    Value::Error(m) => error(format!("{}: {m}", self.program.host[*function])),
                    other => other,
                })?
            }
            Expr::Unary(op, e) => {
                let v = self.eval(e, frame, host)?;
                match op {
                    UnOp::Not => Value::Bool(!v.truthy()),
                    UnOp::Neg => Value::Num(-num(&v)?),
                }
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (self.eval(a, frame, host)?, self.eval(b, frame, host)?);
                Self::binary(*op, &a, &b)?
            }
            Expr::And(a, b) => {
                let v = self.eval(a, frame, host)?;
                if v.truthy() { self.eval(b, frame, host)? } else { v }
            }
            Expr::Or(a, b) => {
                let v = self.eval(a, frame, host)?;
                if v.truthy() { v } else { self.eval(b, frame, host)? }
            }
            Expr::Nullish(a, b) => {
                let v = self.eval(a, frame, host)?;
                if v.is_nullish() { self.eval(b, frame, host)? } else { v }
            }
            Expr::Cond(c, a, b) => {
                if self.eval(c, frame, host)?.truthy() {
                    self.eval(a, frame, host)?
                } else {
                    self.eval(b, frame, host)?
                }
            }
            Expr::Assign { target, value } => {
                let v = self.eval(value, frame, host)?;
                self.assign(target, v.clone(), frame, host)?;
                v
            }
            Expr::Update { target, delta, prefix } => {
                let old = num(&self.read_target(target, frame, host)?)?;
                let new = old + delta;
                self.assign(target, Value::Num(new), frame, host)?;
                Value::Num(if *prefix { new } else { old })
            }
            Expr::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        Item::One(e) => out.push(self.eval(e, frame, host)?),
                        Item::Spread(e) => out.extend(iterate(&self.eval(e, frame, host)?)?),
                    }
                }
                Value::array(out)
            }
            Expr::Record(fields) => {
                let mut out = IndexMap::with_capacity(fields.len());
                for (name, e) in fields {
                    out.insert(name.clone(), self.eval(e, frame, host)?);
                }
                Value::record(out)
            }
            Expr::Template(parts) => {
                let mut out = String::new();
                for part in parts {
                    match part {
                        Part::Text(t) => out.push_str(t),
                        Part::Value(e) => out.push_str(&self.eval(e, frame, host)?.to_string()),
                    }
                }
                Value::str(&out)
            }
            Expr::Optional { object, slot, rest } => {
                let v = self.eval(object, frame, host)?;
                if v.is_nullish() {
                    Value::Undefined
                } else {
                    frame.slots.borrow_mut()[*slot as usize] = v;
                    self.eval(rest, frame, host)?
                }
            }
            Expr::Stash { slot, value } => {
                let v = self.eval(value, frame, host)?;
                frame.slots.borrow_mut()[*slot as usize] = v.clone();
                v
            }
        })
    }

    fn binary(op: BinOp, a: &Value, b: &Value) -> Result<Value> {
        let overflow = || error("integer overflow");
        Ok(match op {
            BinOp::Add => Value::Num(num(a)?.checked_add(num(b)?).ok_or_else(overflow)?),
            BinOp::Sub => Value::Num(num(a)?.checked_sub(num(b)?).ok_or_else(overflow)?),
            BinOp::Mul => Value::Num(num(a)?.checked_mul(num(b)?).ok_or_else(overflow)?),
            BinOp::Concat => Value::str(&format!("{a}{b}")),
            BinOp::Lt => Value::Bool(num(a)? < num(b)?),
            BinOp::Le => Value::Bool(num(a)? <= num(b)?),
            BinOp::Gt => Value::Bool(num(a)? > num(b)?),
            BinOp::Ge => Value::Bool(num(a)? >= num(b)?),
            BinOp::StrLt => Value::Bool(string(a)? < string(b)?),
            BinOp::StrLe => Value::Bool(string(a)? <= string(b)?),
            BinOp::StrGt => Value::Bool(string(a)? > string(b)?),
            BinOp::StrGe => Value::Bool(string(a)? >= string(b)?),
            BinOp::Eq => Value::Bool(a.strict_equals(b)),
            BinOp::Ne => Value::Bool(!a.strict_equals(b)),
            // ToUint32 of the left side, the shift count taken modulo 32.
            BinOp::Ushr => Value::Num(i64::from((num(a)? as u32) >> (num(b)? & 31))),
            BinOp::BitAnd => Value::Num(i64::from((num(a)? as i32) & (num(b)? as i32))),
            BinOp::BitOr => Value::Num(i64::from((num(a)? as i32) | (num(b)? as i32))),
            BinOp::Shl => Value::Num(i64::from((num(a)? as i32).wrapping_shl((num(b)? & 31) as u32))),
        })
    }

    fn map_of(value: &Value) -> Result<Rc<RefCell<IndexMap<crate::value::Key, Value>>>> {
        match value {
            Value::Map(m) => Ok(m.clone()),
            other => Err(error(format!("expected a Map, got {}", other.kind()))),
        }
    }

    fn set_of(value: &Value) -> Result<Rc<RefCell<IndexSet<crate::value::Key>>>> {
        match value {
            Value::Set(s) => Ok(s.clone()),
            other => Err(error(format!("expected a Set, got {}", other.kind()))),
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm per built-in, each short")]
    fn builtin(&self, op: Builtin, args: Vec<Value>, host: &mut dyn Host) -> Result<Value> {
        let a0 = arg(&args, 0);
        let a1 = arg(&args, 1);
        let a2 = arg(&args, 2);
        let callback = |items: &[Value], f: &Value, host: &mut dyn Host| -> Result<Vec<Value>> {
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let index = Value::Num(i64::try_from(i).unwrap_or(i64::MAX));
                out.push(self.call_value(f, vec![item.clone(), index], host)?);
            }
            Ok(out)
        };
        let items = |v: &Value| -> Result<Vec<Value>> { Ok(array(v)?.borrow().clone()) };
        Ok(match op {
            Builtin::ArrayLength => Value::Num(i64::try_from(array(&a0)?.borrow().len()).unwrap_or(i64::MAX)),
            Builtin::ArrayPush => {
                let target = array(&a0)?;
                let mut target = target.borrow_mut();
                target.extend(args.into_iter().skip(1));
                Value::Num(i64::try_from(target.len()).unwrap_or(i64::MAX))
            }
            Builtin::ArrayMap => Value::array(callback(&items(&a0)?, &a1, host)?),
            Builtin::ArrayFilter => {
                let all = items(&a0)?;
                let keep = callback(&all, &a1, host)?;
                Value::array(
                    all.into_iter()
                        .zip(keep)
                        .filter(|(_, k)| k.truthy())
                        .map(|(v, _)| v)
                        .collect(),
                )
            }
            Builtin::ArrayFlatMap => {
                let mut out = Vec::new();
                for v in callback(&items(&a0)?, &a1, host)? {
                    match v {
                        Value::Array(inner) => out.extend(inner.borrow().iter().cloned()),
                        other => out.push(other),
                    }
                }
                Value::array(out)
            }
            Builtin::ArrayForEach => {
                callback(&items(&a0)?, &a1, host)?;
                Value::Undefined
            }
            Builtin::ArraySome | Builtin::ArrayEvery | Builtin::ArrayFind => {
                let all = items(&a0)?;
                for (i, item) in all.iter().enumerate() {
                    let index = Value::Num(i64::try_from(i).unwrap_or(i64::MAX));
                    let hit = self.call_value(&a1, vec![item.clone(), index], host)?.truthy();
                    match (op, hit) {
                        (Builtin::ArraySome, true) => return Ok(Value::Bool(true)),
                        (Builtin::ArrayEvery, false) => return Ok(Value::Bool(false)),
                        (Builtin::ArrayFind, true) => return Ok(item.clone()),
                        _ => {}
                    }
                }
                match op {
                    Builtin::ArraySome => Value::Bool(false),
                    Builtin::ArrayEvery => Value::Bool(true),
                    _ => Value::Undefined,
                }
            }
            Builtin::ArrayIncludes => Value::Bool(items(&a0)?.iter().any(|v| v.strict_equals(&a1))),
            Builtin::ArrayIndexOf => Value::Num(
                items(&a0)?
                    .iter()
                    .position(|v| v.strict_equals(&a1))
                    .map_or(-1, |i| i64::try_from(i).unwrap_or(i64::MAX)),
            ),
            Builtin::ArrayJoin => {
                let sep = match &a1 {
                    Value::Undefined => Rc::from(","),
                    other => string(other)?,
                };
                let parts: Vec<String> = items(&a0)?
                    .iter()
                    .map(|v| if v.is_nullish() { String::new() } else { v.to_string() })
                    .collect();
                Value::str(&parts.join(&sep))
            }
            Builtin::ArraySlice => {
                let all = items(&a0)?;
                let (s, e) = slice_bounds(all.len(), &a1, &a2)?;
                Value::array(all[s..e].to_vec())
            }
            Builtin::ArraySort => {
                let target = array(&a0)?;
                let mut all = target.borrow().clone();
                let mut failure = None;
                all.sort_by(|x, y| {
                    if failure.is_some() {
                        return Ordering::Equal;
                    }
                    let ordering = match &a1 {
                        Value::Undefined => Ok(x.to_string().cmp(&y.to_string())),
                        f => self
                            .call_value(f, vec![x.clone(), y.clone()], host)
                            .and_then(|r| num(&r))
                            .map(|n| n.cmp(&0)),
                    };
                    ordering.unwrap_or_else(|e| {
                        failure = Some(e);
                        Ordering::Equal
                    })
                });
                if let Some(e) = failure {
                    return Err(e);
                }
                *target.borrow_mut() = all;
                a0
            }
            Builtin::ArrayToReversed => {
                let mut all = items(&a0)?;
                all.reverse();
                Value::array(all)
            }
            Builtin::ArrayEntries => Value::array(
                items(&a0)?
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| Value::array(vec![Value::Num(i64::try_from(i).unwrap_or(i64::MAX)), v]))
                    .collect(),
            ),
            Builtin::ArrayFromLength => {
                let n = usize::try_from(num(&a0)?).map_err(|_| error("a negative array length"))?;
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let index = Value::Num(i64::try_from(i).unwrap_or(i64::MAX));
                    out.push(self.call_value(&a1, vec![Value::Undefined, index], host)?);
                }
                Value::array(out)
            }
            Builtin::MapNew => {
                let mut map = IndexMap::new();
                if !a0.is_nullish() {
                    for entry in iterate(&a0)? {
                        let pair = items(&entry)?;
                        map.insert(arg(&pair, 0).key().map_err(error)?, arg(&pair, 1));
                    }
                }
                Value::Map(Rc::new(RefCell::new(map)))
            }
            Builtin::MapGet => Self::map_of(&a0)?
                .borrow()
                .get(&a1.key().map_err(error)?)
                .cloned()
                .unwrap_or(Value::Undefined),
            Builtin::MapSet => {
                Self::map_of(&a0)?.borrow_mut().insert(a1.key().map_err(error)?, a2);
                a0
            }
            Builtin::MapHas => Value::Bool(Self::map_of(&a0)?.borrow().contains_key(&a1.key().map_err(error)?)),
            Builtin::MapDelete => Value::Bool(
                Self::map_of(&a0)?
                    .borrow_mut()
                    .shift_remove(&a1.key().map_err(error)?)
                    .is_some(),
            ),
            Builtin::MapKeys => Value::array(Self::map_of(&a0)?.borrow().keys().map(Value::from_key).collect()),
            Builtin::MapValues => Value::array(Self::map_of(&a0)?.borrow().values().cloned().collect()),
            Builtin::MapEntries => Value::array(iterate(&a0)?),
            Builtin::MapSize => Value::Num(i64::try_from(Self::map_of(&a0)?.borrow().len()).unwrap_or(i64::MAX)),
            Builtin::SetNew => {
                let mut set = IndexSet::new();
                if !a0.is_nullish() {
                    for v in iterate(&a0)? {
                        set.insert(v.key().map_err(error)?);
                    }
                }
                Value::Set(Rc::new(RefCell::new(set)))
            }
            Builtin::SetAdd => {
                Self::set_of(&a0)?.borrow_mut().insert(a1.key().map_err(error)?);
                a0
            }
            Builtin::SetHas => Value::Bool(Self::set_of(&a0)?.borrow().contains(&a1.key().map_err(error)?)),
            Builtin::SetSize => Value::Num(i64::try_from(Self::set_of(&a0)?.borrow().len()).unwrap_or(i64::MAX)),
            Builtin::SetValues => Value::array(iterate(&a0)?),
            Builtin::StrLength => Value::Num(i64::try_from(string(&a0)?.chars().count()).unwrap_or(i64::MAX)),
            Builtin::StrToLower => Value::str(&string(&a0)?.to_lowercase()),
            Builtin::StrToUpper => Value::str(&string(&a0)?.to_uppercase()),
            Builtin::StrIncludes => Value::Bool(string(&a0)?.contains(&*string(&a1)?)),
            Builtin::StrStartsWith => Value::Bool(string(&a0)?.starts_with(&*string(&a1)?)),
            Builtin::StrEndsWith => Value::Bool(string(&a0)?.ends_with(&*string(&a1)?)),
            Builtin::StrIndexOf => {
                let (s, needle) = (string(&a0)?, string(&a1)?);
                Value::Num(
                    s.find(&*needle)
                        .map_or(-1, |byte| i64::try_from(s[..byte].chars().count()).unwrap_or(i64::MAX)),
                )
            }
            Builtin::StrSlice => {
                let s = string(&a0)?;
                let chars: Vec<char> = s.chars().collect();
                let (start, end) = slice_bounds(chars.len(), &a1, &a2)?;
                Value::str(&chars[start..end].iter().collect::<String>())
            }
            Builtin::StrTrim => Value::str(string(&a0)?.trim()),
            Builtin::BytesLength => match &a0 {
                Value::Bytes(b) => Value::Num(i64::try_from(b.len()).unwrap_or(i64::MAX)),
                other => return Err(error(format!("expected bytes, got {}", other.kind()))),
            },
            Builtin::ErrorNew => Value::Error(match &a0 {
                Value::Undefined => Rc::from(""),
                other => Rc::from(other.to_string()),
            }),
            Builtin::ErrorMessage => match &a0 {
                Value::Error(m) => Value::Str(m.clone()),
                other => Value::str(&other.to_string()),
            },
            Builtin::MathRound => a0,
            Builtin::MathMax => Value::Num(num(&a0)?.max(num(&a1)?)),
            Builtin::MathMin => Value::Num(num(&a0)?.min(num(&a1)?)),
            Builtin::Now => Value::Num(
                i64::try_from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis()),
                )
                .unwrap_or(i64::MAX),
            ),
            Builtin::ConsoleError | Builtin::ConsoleLog => {
                let line: Vec<String> = args.iter().map(ToString::to_string).collect();
                if op == Builtin::ConsoleError {
                    eprintln!("{}", line.join(" "));
                } else {
                    println!("{}", line.join(" "));
                }
                Value::Undefined
            }
            Builtin::StringOf => match &a0 {
                Value::Error(m) => Value::str(&format!("Error: {m}")),
                other => Value::str(&other.to_string()),
            },
            Builtin::BufferFromUtf8 => Value::Bytes(Rc::from(string(&a0)?.as_bytes())),
            Builtin::RecordGet => Self::prop(&a0, &string(&a1)?)?,
        })
    }
}
