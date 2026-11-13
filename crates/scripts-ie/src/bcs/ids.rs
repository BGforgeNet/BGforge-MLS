//! Script symbols from the format library's IDS tables.
//!
//! A table's rows are grouped by value in first-seen order, several names per value. Compiling resolves a call
//! name through that grouped order and inverts a table with its first name winning; decompiling lists every row
//! an id has (the record picks between them) and names a value by its last row.

use formats_ie::ids::{Table as IdsTable, native_table};
use std::collections::HashMap;

use super::signature::{Signature, parse_signature};

/// One TRIGGER.IDS or ACTION.IDS row, its signature parsed once.
#[derive(Debug, Clone)]
pub struct Row {
    /// The id.
    pub id: i64,
    /// The row's text.
    pub signature: String,
    /// The parsed signature, when it parses.
    pub parsed: Option<Signature>,
}

/// An install's naming tables, in both directions. Built once per install.
#[derive(Debug, Default)]
pub struct Symbols {
    triggers_by_name: HashMap<String, Vec<Row>>,
    actions_by_name: HashMap<String, Vec<Row>>,
    triggers_by_id: HashMap<i64, Vec<String>>,
    actions_by_id: HashMap<i64, Vec<String>>,
    /// Table (upper case) to lower-cased name to value; the first name met in grouped order wins.
    inverted: HashMap<String, HashMap<String, i32>>,
    /// Table (upper case) to value to name; the last row wins.
    forward: HashMap<String, HashMap<i64, String>>,
}

impl Symbols {
    /// From `(table name, raw bytes)` pairs: a directory of `.ids` files or an install's resources.
    pub fn from_tables(tables: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        let mut parsed: HashMap<String, IdsTable> = HashMap::new();
        for (name, bytes) in tables {
            parsed.insert(name.to_ascii_uppercase(), native_table(&bytes));
        }
        let by_name = |name: &str| -> HashMap<String, Vec<Row>> {
            let mut out: HashMap<String, Vec<Row>> = HashMap::new();
            for (id, signatures) in parsed.get(name).map_or(&[][..], |t| t.groups.as_slice()) {
                for signature in signatures {
                    let call = signature.split('(').next().unwrap_or("").trim().to_lowercase();
                    out.entry(call).or_default().push(Row {
                        id: *id,
                        signature: signature.clone(),
                        parsed: parse_signature(signature),
                    });
                }
            }
            out
        };
        let by_id = |name: &str| -> HashMap<i64, Vec<String>> {
            parsed
                .get(name)
                .map(|t| t.groups.iter().cloned().collect())
                .unwrap_or_default()
        };
        let mut inverted = HashMap::new();
        let mut forward = HashMap::new();
        for (name, table) in &parsed {
            let mut names: HashMap<String, i32> = HashMap::new();
            let mut values: HashMap<i64, String> = HashMap::new();
            for (value, entries) in &table.groups {
                for entry in entries {
                    names.entry(entry.to_lowercase()).or_insert_with(|| to_int32(*value));
                }
                if let Some(last) = entries.last() {
                    values.insert(*value, last.clone());
                }
            }
            inverted.insert(name.clone(), names);
            forward.insert(name.clone(), values);
        }
        Self {
            triggers_by_name: by_name("TRIGGER"),
            actions_by_name: by_name("ACTION"),
            triggers_by_id: by_id("TRIGGER"),
            actions_by_id: by_id("ACTION"),
            inverted,
            forward,
        }
    }

    /// Every TRIGGER.IDS row named `name`, case-insensitively, in grouped order.
    #[must_use]
    pub fn trigger_by_name(&self, name: &str) -> &[Row] {
        self.triggers_by_name
            .get(&name.to_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    /// Every ACTION.IDS row named `name`.
    #[must_use]
    pub fn action_by_name(&self, name: &str) -> &[Row] {
        self.actions_by_name
            .get(&name.to_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    /// Every TRIGGER.IDS row of an id, in file order.
    #[must_use]
    pub fn trigger_rows(&self, id: i64) -> &[String] {
        self.triggers_by_id.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Every ACTION.IDS row of an id, in file order.
    #[must_use]
    pub fn action_rows(&self, id: i64) -> &[String] {
        self.actions_by_id.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Whether the install has a table of this name.
    #[must_use]
    pub fn has_table(&self, table: &str) -> bool {
        self.forward.contains_key(&table.to_ascii_uppercase())
    }

    /// A value's name in a table (its last row), when the table names it.
    #[must_use]
    pub fn name(&self, table: &str, value: i64) -> Option<&str> {
        self.forward
            .get(&table.to_ascii_uppercase())?
            .get(&value)
            .map(String::as_str)
    }

    /// A name's value in a table, case-insensitively, as the stored signed dword.
    #[must_use]
    pub fn value(&self, table: &str, name: &str) -> Option<i32> {
        self.inverted
            .get(&table.to_ascii_uppercase())?
            .get(&name.to_lowercase())
            .copied()
    }
}

/// JavaScript `ToInt32`: wrap modulo 2^32 into the signed range (`0x80000000` reads back as -2147483648).
#[must_use]
pub fn to_int32(v: i64) -> i32 {
    v as i32
}
