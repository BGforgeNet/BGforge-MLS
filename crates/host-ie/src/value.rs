//! The values the host operations take and return, independent of the script engine: each engine's binding converts
//! its own values to and from these at the call boundary. `F` is the engine's function handle, for the operations
//! that call back into the script.

/// A script value as a host operation sees it.
#[derive(Debug, Clone)]
pub enum Val<F> {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    /// A `Uint8Array`.
    Bytes(Vec<u8>),
    Array(Vec<Self>),
    /// A plain object, in property order.
    Record(Vec<(String, Self)>),
    /// A `Map` with number keys, in insertion order (`readTra`'s result).
    NumMap(Vec<(i64, Self)>),
    Func(F),
}

impl<F> Val<F> {
    /// The kind, for a type error's message.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "null",
            Self::Bool(_) => "a boolean",
            Self::Num(_) => "a number",
            Self::Str(_) => "a string",
            Self::Bytes(_) => "bytes",
            Self::Array(_) => "an array",
            Self::Record(_) => "an object",
            Self::NumMap(_) => "a map",
            Self::Func(_) => "a function",
        }
    }

    /// A scalar as written, anything else as its kind, for `--trace`.
    pub fn show(&self) -> String {
        match self {
            Self::Bool(b) => b.to_string(),
            Self::Num(n) => n.to_string(),
            Self::Str(s) => format!("{s:?}"),
            Self::Undefined | Self::Null | Self::Bytes(_) | Self::Array(_) | Self::Record(_) | Self::NumMap(_) => {
                self.kind().to_owned()
            }
            Self::Func(_) => "a function".to_owned(),
        }
    }

    pub const fn is_nullish(&self) -> bool {
        matches!(self, Self::Undefined | Self::Null)
    }

    /// JavaScript truthiness, for the flags the API passes as booleans.
    pub fn truthy(&self) -> bool {
        match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(n) => *n != 0.0 && !n.is_nan(),
            Self::Str(s) => !s.is_empty(),
            Self::Bytes(_) | Self::Array(_) | Self::Record(_) | Self::NumMap(_) | Self::Func(_) => true,
        }
    }

    /// A property of a plain object; `undefined` for any other value or a missing key.
    pub fn prop(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Record(fields) => fields.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            Self::Undefined
            | Self::Null
            | Self::Bool(_)
            | Self::Num(_)
            | Self::Str(_)
            | Self::Bytes(_)
            | Self::Array(_)
            | Self::NumMap(_)
            | Self::Func(_) => None,
        }
    }

    pub fn str(text: impl Into<String>) -> Self {
        Self::Str(text.into())
    }

    /// A count or index as a script number.
    #[expect(
        clippy::cast_precision_loss,
        reason = "counts and indices of game files are far below 2^53"
    )]
    pub const fn count(n: usize) -> Self {
        Self::Num(n as f64)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "the core's integers are field values, far below 2^53"
    )]
    pub const fn int(n: i64) -> Self {
        Self::Num(n as f64)
    }
}
