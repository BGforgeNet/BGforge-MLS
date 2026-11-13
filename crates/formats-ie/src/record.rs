//! Field access over one record's bytes, and the value checks the spec declares, shared by the format modules.

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::table::{Field, Int, Kind, Role, Struct};

/// A field's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// An integer field.
    Int(i64),
    /// A string field's bytes up to the first NUL; a resource reference is bytes, not text.
    Chars(Vec<u8>),
    /// An array field's elements.
    Ints(Vec<i64>),
}

/// The field of the record at `base`, or `None` when it lies past the end of `bytes`.
pub(crate) fn read(bytes: &[u8], base: usize, field: &Field) -> Option<Value> {
    let at = base + field.offset;
    match field.kind {
        Kind::Int(int) => int.read(bytes, at).map(|value| {
            Value::Int(match field.bit_range {
                Some((start, width)) => (value >> start) & ((1_i64 << width) - 1),
                None => value,
            })
        }),
        Kind::Chars(n) => bytes.get(at..at + n).map(|raw| {
            let end = raw.iter().position(|&byte| byte == 0).unwrap_or(n);
            Value::Chars(raw.iter().take(end).copied().collect())
        }),
        Kind::Array { element, count } => (0..count)
            .map(|i| element.read(bytes, at + i * element.size()))
            .collect::<Option<_>>()
            .map(Value::Ints),
    }
}

/// Writes a field of the record at `base` after checking it may be set and the value fits; a refused value
/// changes nothing. A string field takes up to its width of printable ASCII without spaces, NUL-padded; an empty
/// one clears it.
pub(crate) fn write(bytes: &mut [u8], base: usize, field: &Field, value: &Value, path: Path) -> Result<(), Diagnostic> {
    let name = field.name;
    let refuse = |code, message: String| Err(Diagnostic::error(code, Some(path), message));
    if field.role != Role::Data {
        return refuse(Code::ReadOnly, format!("{name} is {:?} and cannot be set", field.role));
    }
    if let (Kind::Chars(n), Value::Chars(text)) = (field.kind, value)
        && (text.len() > n || !text.iter().all(|byte| (0x21..=0x7e).contains(byte)))
    {
        return refuse(
            Code::Charset,
            format!(
                "{name} = {:?} is not up to {n} printable ASCII bytes",
                text.escape_ascii().to_string()
            ),
        );
    }
    restore(bytes, base, field, value, path)
}

/// Restores a field from a stored representation. Unlike an edit, this preserves raw character bytes and
/// structural metadata; the format constructor checks identity and derives section offsets afterwards.
pub(crate) fn restore(
    bytes: &mut [u8],
    base: usize,
    field: &Field,
    value: &Value,
    path: Path,
) -> Result<(), Diagnostic> {
    let name = field.name;
    let refuse = |code, message: String| Err(Diagnostic::error(code, Some(path), message));
    let at = base + field.offset;
    match (field.kind, value) {
        (Kind::Int(int), &Value::Int(v)) => {
            check_range(int, v).or_else(|message| refuse(Code::OutOfRange, format!("{name}: {message}")))?;
            let v = if let Some((start, width)) = field.bit_range {
                let mask = (1_i64 << width) - 1;
                if !(0..=mask).contains(&v) {
                    return refuse(Code::OutOfRange, format!("{name}: {v} does not fit {width} bits"));
                }
                let previous = int.read(bytes, at).ok_or_else(|| outside(path))?;
                (previous & !(mask << start)) | (v << start)
            } else {
                v
            };
            int.write(bytes, at, v).ok_or_else(|| outside(path))
        }
        (Kind::Chars(n), Value::Chars(text)) => {
            if text.len() > n {
                return refuse(
                    Code::Charset,
                    format!(
                        "{name} = {:?} is not up to {n} printable ASCII bytes",
                        text.escape_ascii().to_string()
                    ),
                );
            }
            let target = bytes.get_mut(at..at + n).ok_or_else(|| outside(path))?;
            target.fill(0);
            target.iter_mut().zip(text).for_each(|(slot, &byte)| *slot = byte);
            Ok(())
        }
        (Kind::Array { element, count }, Value::Ints(values)) => {
            if values.len() != count {
                return refuse(
                    Code::WrongKind,
                    format!("{name} has {count} elements, got {}", values.len()),
                );
            }
            for (i, &v) in values.iter().enumerate() {
                check_range(element, v)
                    .or_else(|message| refuse(Code::OutOfRange, format!("{name}[{i}]: {message}")))?;
            }
            for (i, &v) in values.iter().enumerate() {
                element
                    .write(bytes, at + i * element.size(), v)
                    .ok_or_else(|| outside(path))?;
            }
            Ok(())
        }
        (kind, value) => refuse(Code::WrongKind, format!("{name} is {kind:?}, got {value:?}")),
    }
}

/// The spec's value checks over one record: a closed enum's membership, else a domain's bounds, as warnings.
pub(crate) fn value_findings(
    bytes: &[u8],
    base: usize,
    record: &Struct,
    path: impl Fn(&'static str) -> Path,
    found: &mut Vec<Diagnostic>,
) {
    for field in record
        .fields
        .iter()
        .filter(|f| f.closed_enum.is_some() || f.domain.is_some())
    {
        let Some(Value::Int(value)) = read(bytes, base, field) else {
            continue;
        };
        if let Some(allowed) = field.closed_enum {
            if allowed.binary_search(&value).is_err() {
                found.push(Diagnostic::warning(
                    Code::EnumUnknown,
                    Some(path(field.name)),
                    format!(
                        "{} = {value} is none of the {} values its enum lists",
                        field.name,
                        allowed.len()
                    ),
                ));
            }
        } else if let Some((lo, hi)) = field.domain
            && !(lo..=hi).contains(&value)
        {
            found.push(Diagnostic::warning(
                Code::Domain,
                Some(path(field.name)),
                format!("{} = {value} is outside its domain [{lo}, {hi}]", field.name),
            ));
        }
    }
}

/// Zeroes the bits of each packed slot of a record that its parts do not cover, as the canonical encoding writes
/// them: the spec reads and writes only the parts.
pub(crate) fn mask_packed(record: &mut [u8], layout: &Struct) {
    for field in layout.fields {
        if let (Some(mask), Kind::Int(int)) = (field.packed_mask, field.kind)
            && let Some(value) = int.read(record, field.offset)
        {
            // A masked value has only bits the slot's codec holds, so the write cannot be refused.
            let _ = int.write(record, field.offset, value & mask);
        }
    }
}

/// Writes an integer field of a record, refusing a value its codec cannot hold.
pub(crate) fn put(record: &mut [u8], field: &Field, value: i64) -> Result<(), Diagnostic> {
    let too_large = |message: String| Diagnostic::error(Code::TooLarge, None, format!("{}: {message}", field.name));
    let Kind::Int(int) = field.kind else {
        return Err(too_large("not an integer field".to_owned()));
    };
    check_range(int, value).map_err(too_large)?;
    int.write(record, field.offset, value)
        .ok_or_else(|| too_large("past the end of the record".to_owned()))
}

/// An unsigned field of the record at `base`, or `None` when it does not fit in `bytes`.
pub(crate) fn uint(bytes: &[u8], base: usize, field: &Field) -> Option<usize> {
    let Kind::Int(int) = field.kind else { return None };
    usize::try_from(int.read(bytes, base + field.offset)?).ok()
}

pub(crate) fn check_range(int: Int, value: i64) -> Result<(), String> {
    let (lo, hi) = int.range();
    if (lo..=hi).contains(&value) {
        Ok(())
    } else {
        Err(format!("{value} is outside {int:?} [{lo}, {hi}]"))
    }
}

pub(crate) fn section_path(section: SectionId) -> Path {
    Path {
        section,
        index: None,
        field: None,
    }
}

pub(crate) fn no_record(section: SectionId, index: usize, count: usize) -> Diagnostic {
    Diagnostic::error(
        Code::IndexOutOfRange,
        Some(Path {
            section,
            index: Some(index),
            field: None,
        }),
        format!("{section:?} has {count} records, no record {index}"),
    )
}

/// A read or write past the end of a section that decode found readable: the tables and the bytes disagree.
pub(crate) fn outside(path: Path) -> Diagnostic {
    Diagnostic::error(
        Code::SectionOutsideFile,
        Some(path),
        "the field lies past the end of the file".to_owned(),
    )
}

/// A list index as a signed number. Lists here hold far fewer than `i64::MAX` records, as each record has bytes.
pub(crate) fn as_i64(index: usize) -> i64 {
    i64::try_from(index).unwrap_or(i64::MAX)
}
