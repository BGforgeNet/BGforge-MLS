//! Compile-time types. TypeScript's types reduced to what the subset needs: primitives, containers, object shapes
//! (interfaces and object literals), classes, functions, host objects, and optionality. A literal type is its base
//! type; a union other than `T | undefined` (or `| null`) of one base type is outside the subset.

use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Num,
    Str,
    Bool,
    Void,
    Undef,
    Null,
    /// The type of an expression that does not complete (`throw`), assignable to anything.
    Never,
    /// `Uint8Array` and `Buffer`.
    Bytes,
    Error,
    Array(Rc<Ty>),
    Tuple(Rc<[Ty]>),
    Map(Rc<Ty>, Rc<Ty>),
    Set(Rc<Ty>),
    /// `Record<string, T>`.
    Record(Rc<Ty>),
    /// An interface or object literal type.
    Obj(Rc<Shape>),
    Class(usize),
    Fn(Rc<Sig>),
    /// `T | undefined` or `T | null`.
    Opt(Rc<Ty>),
    /// A host object type (`NativeCore`, `ModHost`), by its index in the host declarations.
    Host(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// Name, type, optional.
    pub fields: Vec<(Rc<str>, Ty, bool)>,
}

impl Shape {
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&(Rc<str>, Ty, bool)> {
        self.fields.iter().find(|(n, _, _)| &**n == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sig {
    /// Type, optional.
    pub params: Vec<(Ty, bool)>,
    pub ret: Ty,
}

impl Ty {
    #[must_use]
    #[expect(clippy::wildcard_enum_match_arm, reason = "every type but the optional ones wraps")]
    pub fn opt(inner: Ty) -> Self {
        match inner {
            Self::Opt(_) | Self::Undef | Self::Null => inner,
            other => Self::Opt(Rc::new(other)),
        }
    }

    #[must_use]
    pub fn array(inner: Ty) -> Self {
        Self::Array(Rc::new(inner))
    }

    /// The type with optionality removed: what a use site that the program checked (or the runtime checks) sees.
    #[must_use]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "every type but an optional one is already required"
    )]
    pub fn required(&self) -> &Ty {
        match self {
            Self::Opt(inner) => inner,
            other => other,
        }
    }

    /// The element type a `for`-`of` over this type yields, and of what an array spread of it contributes.
    #[must_use]
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only collections are iterable; the rest yield None"
    )]
    pub fn element(&self) -> Option<Ty> {
        match self.required() {
            Self::Array(t) | Self::Set(t) => Some((**t).clone()),
            Self::Tuple(ts) => common(ts),
            Self::Map(k, v) => Some(Self::Tuple(Rc::from([(**k).clone(), (**v).clone()]))),
            _ => None,
        }
    }
}

/// The one type every member of a tuple has, for iterating it.
fn common(types: &[Ty]) -> Option<Ty> {
    let first = types.first()?;
    types.iter().all(|t| t == first).then(|| first.clone())
}

/// Whether a value of `from` may stand where `to` is expected. Optionality is checked loosely: a `T | undefined`
/// passes where `T` is expected, and the runtime checks the value where it is used.
#[must_use]
pub fn assignable(from: &Ty, to: &Ty, classes: &dyn Fn(usize, usize) -> bool) -> bool {
    match (from, to) {
        (Ty::Never, _) => true,
        (a, b) if a == b => true,
        (Ty::Undef | Ty::Null, Ty::Opt(_)) => true,
        (Ty::Opt(a), Ty::Opt(b)) => assignable(a, b, classes),
        (Ty::Opt(a), b) => assignable(a, b, classes),
        (a, Ty::Opt(b)) => assignable(a, b, classes),
        (Ty::Array(a), Ty::Array(b)) | (Ty::Set(a), Ty::Set(b)) | (Ty::Record(a), Ty::Record(b)) => {
            assignable(a, b, classes)
        }
        (Ty::Tuple(ts), Ty::Array(b)) => ts.iter().all(|t| assignable(t, b, classes)),
        (Ty::Tuple(a), Ty::Tuple(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| assignable(x, y, classes))
        }
        (Ty::Map(ka, va), Ty::Map(kb, vb)) => assignable(ka, kb, classes) && assignable(va, vb, classes),
        (Ty::Obj(a), Ty::Obj(b)) => b.fields.iter().all(|(name, ty, optional)| match a.field(name) {
            Some((_, have, _)) => assignable(have, ty, classes),
            None => *optional,
        }),
        (Ty::Obj(a), Ty::Record(b)) => a.fields.iter().all(|(_, t, _)| assignable(t, b, classes)),
        (Ty::Class(a), Ty::Class(b)) => classes(*a, *b),
        (Ty::Fn(a), Ty::Fn(b)) => {
            a.params.len() <= b.params.len()
                && a.params
                    .iter()
                    .zip(&b.params)
                    .all(|((x, _), (y, _))| assignable(y, x, classes) || assignable(x, y, classes))
                && (b.ret == Ty::Void || assignable(&a.ret, &b.ret, classes))
        }
        _ => false,
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Num => f.write_str("number"),
            Self::Str => f.write_str("string"),
            Self::Bool => f.write_str("boolean"),
            Self::Void => f.write_str("void"),
            Self::Undef => f.write_str("undefined"),
            Self::Null => f.write_str("null"),
            Self::Never => f.write_str("never"),
            Self::Bytes => f.write_str("Uint8Array"),
            Self::Error => f.write_str("Error"),
            Self::Array(t) => write!(f, "{t}[]"),
            Self::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(ToString::to_string).collect();
                write!(f, "[{}]", parts.join(", "))
            }
            Self::Map(k, v) => write!(f, "Map<{k}, {v}>"),
            Self::Set(t) => write!(f, "Set<{t}>"),
            Self::Record(t) => write!(f, "Record<string, {t}>"),
            Self::Obj(s) => {
                let parts: Vec<String> = s
                    .fields
                    .iter()
                    .map(|(n, t, o)| format!("{n}{}: {t}", if *o { "?" } else { "" }))
                    .collect();
                write!(f, "{{ {} }}", parts.join("; "))
            }
            Self::Class(c) => write!(f, "class #{c}"),
            Self::Fn(s) => {
                let parts: Vec<String> = s.params.iter().map(|(t, _)| t.to_string()).collect();
                write!(f, "({}) => {}", parts.join(", "), s.ret)
            }
            Self::Opt(t) => write!(f, "{t} | undefined"),
            Self::Host(h) => write!(f, "host #{h}"),
        }
    }
}
