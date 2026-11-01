//! Runtime values. Numbers are 64-bit integers (every codec the API reads is an integer codec, and the mods do
//! integer arithmetic only); strings are immutable and shared; arrays, maps, sets, records and class instances
//! are shared mutable cells, as JavaScript objects are references.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use indexmap::{IndexMap, IndexSet};

/// A `Map` or `Set` key: JavaScript compares those by value for primitives, by identity for objects; the mods key
/// by strings and numbers only.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Num(i64),
    Str(Rc<str>),
    Bool(bool),
    Undefined,
    Null,
}

/// A class instance: its class and its fields in slot order, inherited fields first.
#[derive(Debug)]
pub struct Object {
    pub class: usize,
    pub fields: RefCell<Vec<Value>>,
}

/// A function value: a compiled function, the frame it closes over, and the `this` an arrow function keeps.
#[derive(Debug)]
pub struct Closure {
    pub function: usize,
    pub env: Option<Rc<Frame>>,
    pub this: Value,
}

/// One invocation's variables; a closure keeps its defining frame alive.
#[derive(Debug)]
pub struct Frame {
    pub slots: RefCell<Vec<Value>>,
    pub parent: Option<Rc<Frame>>,
    pub this: Value,
}

#[derive(Debug, Clone)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(i64),
    Str(Rc<str>),
    Bytes(Rc<[u8]>),
    Array(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<IndexMap<Key, Value>>>),
    Set(Rc<RefCell<IndexSet<Key>>>),
    /// An object literal, an interface value, a `Record<string, T>`: properties by name in insertion order.
    Record(Rc<RefCell<IndexMap<Rc<str>, Value>>>),
    Object(Rc<Object>),
    Func(Rc<Closure>),
    /// A host object (`NativeCore`, `ModHost`), by the host's own index.
    Host(usize),
    /// A thrown or constructed `Error`, by its message.
    Error(Rc<str>),
}

impl Value {
    #[must_use]
    pub fn str(text: &str) -> Self {
        Self::Str(Rc::from(text))
    }

    #[must_use]
    pub fn array(items: Vec<Value>) -> Self {
        Self::Array(Rc::new(RefCell::new(items)))
    }

    #[must_use]
    pub fn record(fields: IndexMap<Rc<str>, Value>) -> Self {
        Self::Record(Rc::new(RefCell::new(fields)))
    }

    /// JavaScript truthiness.
    #[must_use]
    pub fn truthy(&self) -> bool {
        match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(n) => *n != 0,
            Self::Str(s) => !s.is_empty(),
            Self::Bytes(_)
            | Self::Array(_)
            | Self::Map(_)
            | Self::Set(_)
            | Self::Record(_)
            | Self::Object(_)
            | Self::Func(_)
            | Self::Host(_)
            | Self::Error(_) => true,
        }
    }

    #[must_use]
    pub fn is_nullish(&self) -> bool {
        matches!(self, Self::Undefined | Self::Null)
    }

    /// JavaScript `===`: primitives by value, everything else by identity.
    #[must_use]
    pub fn strict_equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Undefined, Self::Undefined) | (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => Rc::ptr_eq(a, b),
            (Self::Array(a), Self::Array(b)) => Rc::ptr_eq(a, b),
            (Self::Map(a), Self::Map(b)) => Rc::ptr_eq(a, b),
            (Self::Set(a), Self::Set(b)) => Rc::ptr_eq(a, b),
            (Self::Record(a), Self::Record(b)) => Rc::ptr_eq(a, b),
            (Self::Object(a), Self::Object(b)) => Rc::ptr_eq(a, b),
            (Self::Func(a), Self::Func(b)) => Rc::ptr_eq(a, b),
            (Self::Host(a), Self::Host(b)) => a == b,
            (Self::Error(a), Self::Error(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// The key a `Map` or `Set` files this value under.
    ///
    /// # Errors
    /// An object used as a key; the subset keys by primitives only.
    #[expect(clippy::wildcard_enum_match_arm, reason = "every non-primitive is one refusal")]
    pub fn key(&self) -> Result<Key, String> {
        Ok(match self {
            Self::Num(n) => Key::Num(*n),
            Self::Str(s) => Key::Str(s.clone()),
            Self::Bool(b) => Key::Bool(*b),
            Self::Undefined => Key::Undefined,
            Self::Null => Key::Null,
            other => return Err(format!("{} cannot key a Map or Set in the subset", other.kind())),
        })
    }

    /// A key back as a value.
    #[must_use]
    pub fn from_key(key: &Key) -> Self {
        match key {
            Key::Num(n) => Self::Num(*n),
            Key::Str(s) => Self::Str(s.clone()),
            Key::Bool(b) => Self::Bool(*b),
            Key::Undefined => Self::Undefined,
            Key::Null => Self::Null,
        }
    }

    /// What kind of value this is, for messages.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "null",
            Self::Bool(_) => "a boolean",
            Self::Num(_) => "a number",
            Self::Str(_) => "a string",
            Self::Bytes(_) => "bytes",
            Self::Array(_) => "an array",
            Self::Map(_) => "a Map",
            Self::Set(_) => "a Set",
            Self::Record(_) => "an object",
            Self::Object(_) => "an instance",
            Self::Func(_) => "a function",
            Self::Host(_) => "a host object",
            Self::Error(_) => "an Error",
        }
    }
}

/// JavaScript `String(value)` for what the mods print: numbers, strings, booleans, nullish values, errors.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Undefined => f.write_str("undefined"),
            Self::Null => f.write_str("null"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Num(n) => write!(f, "{n}"),
            Self::Str(s) => f.write_str(s),
            Self::Error(m) => write!(f, "Error: {m}"),
            Self::Array(items) => {
                let items = items.borrow();
                let parts: Vec<String> = items.iter().map(ToString::to_string).collect();
                f.write_str(&parts.join(","))
            }
            Self::Bytes(_) | Self::Map(_) | Self::Set(_) | Self::Record(_) | Self::Object(_) | Self::Host(_) => {
                f.write_str("[object Object]")
            }
            Self::Func(_) => f.write_str("function"),
        }
    }
}
