//! IDS tables read as `binary/src/archive/ids.ts` reads them, and the symbols both script directions use.
//!
//! A table's rows are grouped by value in first-seen order, several names per value. Compiling resolves a call
//! name through that grouped order and inverts a table with its first name winning; decompiling lists every row
//! an id has (the record picks between them) and names a value by its last row, as `parseIds` does.

use std::collections::HashMap;

use super::signature::{Signature, parse_signature};

/// One table: values in first-seen order, each with every name the file gives it, in file order.
#[derive(Debug, Default, Clone)]
pub struct IdsTable {
    /// Value and names.
    pub groups: Vec<(i64, Vec<String>)>,
}

/// JavaScript's `\s` over the windows-1252 range a table is decoded to: the controls 9 to 13, space, no-break space.
fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}')
}

/// JavaScript `Number(text)` when it is an integer: decimal (sign, fraction and exponent allowed), or an unsigned
/// `0x`, `0o` or `0b` literal. Anything else, or a non-integer, is no row.
pub fn js_integer(text: &str) -> Option<i64> {
    let radix = |prefix: &str, base: u32| {
        let lower = text.to_ascii_lowercase();
        let digits = lower.strip_prefix(prefix)?;
        (!digits.is_empty())
            .then(|| i64::from_str_radix(digits, base).ok())
            .flatten()
    };
    if let Some(v) = radix("0x", 16).or_else(|| radix("0o", 8)).or_else(|| radix("0b", 2)) {
        return Some(v);
    }
    let decimal = text
        .strip_prefix(['+', '-'])
        .unwrap_or(text)
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'));
    if !decimal || text.is_empty() {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    (value.is_finite() && value.fract() == 0.0 && value.abs() < 9.0e15).then_some(value as i64)
}

/// Decodes a table's bytes as windows-1252 (what `TextDecoder("latin1")` is), decrypting first when they carry the
/// 0xFFFF marker (IESDP encryption.htm).
pub fn decode_text_resource(bytes: &[u8]) -> String {
    const KEY: [u8; 64] = [
        0x88, 0xa8, 0x8f, 0xba, 0x8a, 0xd3, 0xb9, 0xf5, 0xed, 0xb1, 0xcf, 0xea, 0xaa, 0xe4, 0xb5, 0xfb, 0xeb, 0x82,
        0xf9, 0x90, 0xca, 0xc9, 0xb5, 0xe7, 0xdc, 0x8e, 0xb7, 0xac, 0xee, 0xf7, 0xe0, 0xca, 0x8e, 0xea, 0xca, 0x80,
        0xce, 0xc5, 0xad, 0xb7, 0xc4, 0xd0, 0x84, 0x93, 0xd5, 0xf0, 0xeb, 0xc8, 0xb4, 0x9d, 0xcc, 0xaf, 0xa5, 0x95,
        0xba, 0x99, 0x87, 0xd2, 0x9d, 0xe3, 0x91, 0xba, 0x90, 0xca,
    ];
    let plain: Vec<u8> = if bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xff {
        bytes[2..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ KEY[i % KEY.len()])
            .collect()
    } else {
        bytes.to_vec()
    };
    plain.into_iter().map(windows_1252).collect()
}

/// One windows-1252 byte as its character; the five bytes the encoding leaves undefined map to their C1 controls,
/// as the WHATWG decoder does.
fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}',
        '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}',
        '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}',
        '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        other => char::from(other),
    }
}

/// `^(\S+)\s+(\S.*)$` over each trimmed line split on `\r?\n`, the value a JavaScript integer.
pub fn parse_table(text: &str) -> IdsTable {
    let mut table = IdsTable::default();
    let mut index: HashMap<i64, usize> = HashMap::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim_matches(js_space);
        let Some(split) = line.find(js_space) else {
            continue;
        };
        let (first, rest) = (&line[..split], line[split..].trim_start_matches(js_space));
        // `.` does not cross a line terminator, so a lone CR inside the name fails the pattern.
        if rest.is_empty() || rest.contains(['\r', '\u{2028}', '\u{2029}']) {
            continue;
        }
        let Some(value) = js_integer(first) else {
            continue;
        };
        let slot = *index.entry(value).or_insert_with(|| {
            table.groups.push((value, Vec::new()));
            table.groups.len() - 1
        });
        table.groups[slot].1.push(rest.to_owned());
    }
    table
}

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
            parsed.insert(name.to_ascii_uppercase(), parse_table(&decode_text_resource(&bytes)));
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
