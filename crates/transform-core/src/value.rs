use serde::{Deserialize, Serialize};

/// Immutable compile-time values. Engine names and calls are syntax, never executable callbacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Value {
    Int {
        value: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    String {
        value: String,
    },
    Bool {
        value: bool,
    },
    Array {
        items: Vec<Value>,
    },
    Record {
        fields: Vec<(String, Value)>,
    },
    /// A module namespace retains lazy exported bindings until a member is read.
    Namespace {
        scope: usize,
    },
    Strref {
        r#ref: StringReference,
    },
    Object {
        spec: String,
    },
    Function {
        name: String,
        function: usize,
        closure: usize,
    },
    Symbol {
        name: String,
    },
    Call {
        name: String,
        args: Vec<Value>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "camelCase", deny_unknown_fields)]
pub enum StringReference {
    Tra {
        id: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        sound: Option<String>,
    },
    Tlk {
        id: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        sound: Option<String>,
    },
    TlkForced {
        id: i32,
        text: String,
    },
}

impl Value {
    pub(crate) fn work(&self) -> u64 {
        let mut pending = vec![self];
        let mut cost = 0_u64;
        while let Some(value) = pending.pop() {
            cost = cost.saturating_add(1);
            let bytes = match value {
                Self::Int { text, .. } => text.as_ref().map_or(0, String::len),
                Self::String { value } => value.len(),
                Self::Object { spec } => spec.len(),
                Self::Function { name, .. } | Self::Symbol { name } => name.len(),
                Self::Array { items } => {
                    pending.extend(items);
                    0
                }
                Self::Record { fields } => {
                    for (name, value) in fields {
                        cost = cost.saturating_add(name.len() as u64);
                        pending.push(value);
                    }
                    0
                }
                Self::Call { name, args } => {
                    pending.extend(args);
                    name.len()
                }
                Self::Strref { r#ref } => match r#ref {
                    StringReference::Tra { sound, .. } | StringReference::Tlk { sound, .. } => {
                        sound.as_ref().map_or(0, String::len)
                    }
                    StringReference::TlkForced { text, .. } => text.len(),
                },
                Self::Bool { .. } | Self::Namespace { .. } => 0,
            };
            cost = cost.saturating_add(bytes as u64);
        }
        cost
    }
    pub(crate) fn int(value: i32) -> Self {
        Self::Int { value, text: None }
    }
    pub(crate) fn string(value: impl Into<String>) -> Self {
        Self::String { value: value.into() }
    }
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Int { .. } => "an integer".into(),
            Self::String { .. } => "a string".into(),
            Self::Bool { .. } => "a boolean".into(),
            Self::Array { .. } => "an array".into(),
            Self::Record { .. } | Self::Namespace { .. } => "an object".into(),
            Self::Strref { r#ref } => format!(
                "a {}() reference",
                match r#ref {
                    StringReference::Tra { .. } => "tra",
                    StringReference::Tlk { .. } => "tlk",
                    StringReference::TlkForced { .. } => "tlkForced",
                }
            ),
            Self::Object { .. } => "an object specifier".into(),
            Self::Function { .. } => "a function".into(),
            Self::Symbol { name } => format!("the engine name '{name}', known only in game"),
            Self::Call { name, .. } => format!("the engine call '{name}(...)', known only in game"),
        }
    }

    pub(crate) fn argument(&self, separator: &str) -> Result<String, String> {
        fn quote(text: &str) -> Result<String, String> {
            if !text.contains('"') {
                Ok(format!("\"{text}\""))
            } else if !text.contains('~') {
                Ok(format!("~{text}~"))
            } else {
                Err("a string holding both '\"' and '~' has no WeiDU spelling".into())
            }
        }
        match self {
            Self::Int { value, text } => Ok(text.clone().unwrap_or_else(|| value.to_string())),
            Self::String { value } => quote(value),
            Self::Symbol { name } => Ok(name.clone()),
            Self::Object { spec } => if spec.starts_with('[') { Ok(spec.clone()) } else { quote(spec) },
            Self::Call { name, args } => Ok(format!("{name}({})", args.iter().map(|v| v.argument(separator))
                .collect::<Result<Vec<_>, _>>()?.join(separator))),
            Self::Strref { r#ref } => match r#ref {
                StringReference::Tra { sound: Some(_), .. } | StringReference::Tlk { sound: Some(_), .. } =>
                    Err(format!("a sound belongs to dialog text; an argument takes {}(n)",
                        if matches!(r#ref, StringReference::Tra { .. }) { "tra" } else { "tlk" })),
                StringReference::Tra { id, .. } => Ok(format!("@{id}")),
                StringReference::Tlk { id, .. } => Ok(id.to_string()),
                StringReference::TlkForced { .. } => Err("tlkForced() is dialog text; an action or trigger argument takes tlk()".into()),
            },
            Self::Array { items } => match items.as_slice() {
                [a @ Self::Int { .. }, b @ Self::Int { .. }] => Ok(format!("[{}.{}]", a.argument(separator)?, b.argument(separator)?)),
                [Self::Symbol { name }] => Err(format!("[{name}] is an array to TypeScript; write an object specifier as obj(\"[{name}]\")")),
                _ => Err("an array exists only at compile time; an argument takes one of its elements, or a pair of integers as a point".into()),
            },
            Self::Bool { .. } => Err("a boolean has no WeiDU spelling; pass 1 or 0".into()),
            Self::Record { .. } | Self::Namespace { .. } => Err("an object exists only at compile time; pass one of its fields".into()),
            Self::Function { name, .. } => Err(format!("'{name}' is a function, not a value an argument can take")),
        }
    }
}
