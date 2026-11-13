//! Ordered IDS rows and the distinct installed-table and animation projections.

use crate::text_resource::{Diagnostic, Encoding, Source, whitespace};
use std::collections::HashMap;
use std::ops::Range;

/// The declarative syntax, consumer policies and conformance cases compiled into this library.
pub const SPEC: &str = include_str!("../spec/ids.json");

/// Consumer policy for installed IDS bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Full names, all aliases, XOR and CP1252.
    Archive,
    /// Full names within the native script integer domain.
    Native,
    /// Hex-only first codes, uppercased, CP1252 without XOR.
    Animation,
}

/// One readable row, in original order.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// JavaScript-compatible finite integer-valued number.
    pub value: f64,
    /// Complete remainder, or the animation code.
    name: Name,
    /// Original numeric spelling.
    pub spelling: Range<usize>,
    /// Whole trimmed row's source range.
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Name {
    Source(Range<usize>),
    Uppercase(String),
}

/// Opened IDS source, including malformed rows in its unchanged source.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// Original and decoded source.
    pub source: Source,
    /// Readable rows under the selected policy.
    pub entries: Vec<Entry>,
    /// Recoverable findings.
    pub diagnostics: Vec<Diagnostic>,
}

impl Document {
    /// A row's name, borrowed from the source unless the animation view uppercased it.
    #[must_use]
    pub fn name<'a>(&'a self, entry: &'a Entry) -> &'a str {
        match &entry.name {
            Name::Source(range) => &self.source.text[range.clone()],
            Name::Uppercase(name) => name,
        }
    }
}

/// Decode installed bytes without refusing damaged content.
#[must_use]
pub fn decode(bytes: &[u8], profile: Profile) -> Document {
    let source = Source::decode(bytes, Encoding::Windows1252, profile != Profile::Animation);
    let mut diagnostics = source.diagnostics();
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut offset = 0;
    for raw in source.text.split_inclusive('\n') {
        let line = raw.trim_matches(whitespace);
        let start = offset + raw.len() - raw.trim_start_matches(whitespace).len();
        offset += raw.len();
        if line.is_empty() || line == "IDS" || line.starts_with("IDS ") {
            continue;
        }
        let split = line.find(whitespace);
        if split.is_none() && integer(line).is_some() {
            continue;
        }
        let parsed = split.and_then(|split| {
            let spelling = &line[..split];
            let rest = line[split..].trim_start_matches(whitespace);
            match profile {
                Profile::Archive | Profile::Native => {
                    if rest.is_empty() || rest.contains(['\r', '\n', '\u{2028}', '\u{2029}']) {
                        return None;
                    }
                    let name_start = start + line.len() - rest.len();
                    Some((
                        if profile == Profile::Native {
                            // The native table retains the exact spelling for its i64 grouping below.
                            native_integer(spelling)? as f64
                        } else {
                            integer(spelling)?
                        },
                        spelling,
                        Name::Source(name_start..start + line.len()),
                    ))
                }
                Profile::Animation => {
                    let digits = spelling.strip_prefix("0x").or_else(|| spelling.strip_prefix("0X"))?;
                    let end = digits.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(digits.len());
                    let value = radix(&digits[..end], 16)?;
                    let code = rest.split(whitespace).next()?;
                    if code.is_empty() {
                        return None;
                    }
                    let needs_uppercase = if code.is_ascii() {
                        code.bytes().any(|c| c.is_ascii_lowercase())
                    } else {
                        code.chars().any(char::is_lowercase)
                    };
                    let name_start = start + line.len() - rest.len();
                    Some((
                        value,
                        spelling,
                        if needs_uppercase {
                            Name::Uppercase(code.to_uppercase())
                        } else {
                            Name::Source(name_start..name_start + code.len())
                        },
                    ))
                }
            }
        });
        let range = start..start + line.len();
        if let Some((value, spelling, name)) = parsed {
            if profile == Profile::Animation && !seen.insert(value.to_bits()) {
                continue;
            }
            entries.push(Entry {
                value,
                spelling: start..start + spelling.len(),
                name,
                range,
            });
        } else {
            diagnostics.push(Diagnostic {
                code: "invalid-row",
                message: "Expected a numeric IDS value and a name".to_owned(),
                span: source.span(range),
            });
        }
    }
    Document {
        source,
        entries,
        diagnostics,
    }
}

/// JavaScript integer-valued Number conversion, without narrowing to a script integer.
#[must_use]
pub fn integer(text: &str) -> Option<f64> {
    for (prefix, base) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(digits) = text.strip_prefix(prefix) {
            return radix(digits, base);
        }
    }
    if text.is_empty()
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    (value.is_finite() && value.fract() == 0.0).then_some(if value == 0.0 { 0.0 } else { value })
}

fn radix(text: &str, base: u32) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    if !text.bytes().all(|b| char::from(b).is_digit(base)) {
        return None;
    }
    if let Ok(value) = u64::from_str_radix(text, base) {
        // One integer-to-float conversion rounds once, as Number does.
        return Some(value as f64);
    }
    let mut bits = 0_usize;
    let mut significand = 0_u64;
    let mut round = false;
    let mut sticky = false;
    for c in text.chars() {
        let digit = c.to_digit(base)?;
        for shift in (0..base.trailing_zeros()).rev() {
            let bit = (digit >> shift) & 1;
            if bits == 0 && bit == 0 {
                continue;
            }
            if bits < 53 {
                significand = (significand << 1) | u64::from(bit);
            } else if bits == 53 {
                round = bit != 0;
            } else {
                sticky |= bit != 0;
            }
            bits += 1;
        }
    }
    if bits > 1024 {
        return None;
    }
    if round && (sticky || significand & 1 != 0) {
        significand += 1;
    }
    let exponent = i32::try_from(bits.saturating_sub(53)).ok()?;
    // The significand contains at most 54 bits after carry; multiplying by a power of two is exact.
    let value = (significand as f64) * 2_f64.powi(exponent);
    value.is_finite().then_some(value)
}

/// Script integer conversion. Decimal values retain the existing exact-integer domain.
#[must_use]
pub fn native_integer(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    for (prefix, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = lower.strip_prefix(prefix) {
            return i64::from_str_radix(digits, base).ok();
        }
    }
    let value = integer(text)?;
    // The finite magnitude bound proves the signed integer conversion is in range.
    (value.abs() < 9.0e15).then_some(value as i64)
}

/// Script table aliases grouped by value in first-seen order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Table {
    /// Numeric value and every full name in source order.
    pub groups: Vec<(i64, Vec<String>)>,
}

/// The script-facing numeric projection of the shared reader.
#[must_use]
pub fn native_table(bytes: &[u8]) -> Table {
    let doc = decode(bytes, Profile::Native);
    let mut table = Table::default();
    let mut index = HashMap::new();
    for entry in &doc.entries {
        let Some(value) = native_integer(&doc.source.text[entry.spelling.clone()]) else {
            continue;
        };
        let slot = *index.entry(value).or_insert_with(|| {
            table.groups.push((value, Vec::new()));
            table.groups.len() - 1
        });
        table.groups[slot].1.push(doc.name(entry).to_owned());
    }
    table
}
