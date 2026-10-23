//! ITM v1: a tolerant decoder, and field access by name over the decoded document.
//!
//! Layout, as the TypeScript parser reads it: a fixed header, the ability records at the header's abilities offset
//! (count from the header), then the effect records from the header's effects offset to the end of the file. The
//! header and each ability own a range of that flat effect list.

use std::fmt;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::table::{Field, Int, Kind, Role, Struct};

mod tables {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/itm_tables.rs"));
}

use tables::{
    ABILITIES_COUNT, ABILITIES_OFFSET, ABILITY, ABILITY_EFFECTS_COUNT, ABILITY_EFFECTS_INDEX, EFFECT, EFFECTS_OFFSET,
    HEADER, HEADER_EFFECTS_COUNT, HEADER_EFFECTS_INDEX, SIGNATURE, SIGNATURE_FIELD, VERSION, VERSION_FIELD,
};

/// Strictness policy: a section whose count is zero is never read, so its stored offset is not checked. Shipped
/// BG2:EE creatures store such an offset past the end of the file, and WeiDU patches them without complaint.
const IGNORE_OFFSET_OF_EMPTY_SECTION: bool = true;

/// The hash of the spec export these tables were generated from; a host checks it against the export it was built
/// with.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// Why decode refused the bytes: they are not an ITM v1 file this decoder reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Fewer bytes than the header.
    TooShort {
        /// Bytes given.
        len: usize,
        /// Header size.
        need: usize,
    },
    /// The first four bytes are not the ITM signature.
    Signature {
        /// The bytes found.
        found: Vec<u8>,
    },
    /// The version is not V1.
    Version {
        /// The bytes found.
        found: Vec<u8>,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, need } => write!(f, "{len} bytes, the ITM header needs {need}"),
            Self::Signature { found } => {
                write!(
                    f,
                    "signature {:?}, expected {:?}",
                    found.escape_ascii().to_string(),
                    SIGNATURE.escape_ascii().to_string()
                )
            }
            Self::Version { found } => {
                write!(
                    f,
                    "version {:?}, expected {:?}",
                    found.escape_ascii().to_string(),
                    VERSION.escape_ascii().to_string()
                )
            }
        }
    }
}

impl std::error::Error for Refused {}

/// Where a section's records are, or that they could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionState {
    /// `count` records starting at byte `offset`.
    Readable {
        /// Byte offset of the first record.
        offset: usize,
        /// Number of records.
        count: usize,
    },
    /// The section's records lie outside the file; a diagnostic says why.
    Unreadable,
}

/// A record of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The header.
    Header,
    /// Ability `n`.
    Ability(usize),
    /// Effect `n` of the flat effect list.
    Effect(usize),
}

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

/// A decoded ITM: the file's bytes, with where each section lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    bytes: Vec<u8>,
    abilities: SectionState,
    effects: SectionState,
}

/// Decodes an ITM v1 file. Refuses only bytes that are not one (wrong signature or version, shorter than the
/// header); any other fault becomes a diagnostic, and a section that lies outside the file is marked unreadable.
///
/// # Errors
///
/// [`Refused`] when the signature or the version does not match, or the bytes are shorter than the header.
pub fn decode(bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    let too_short = || Refused::TooShort {
        len: bytes.len(),
        need: HEADER.size,
    };
    if bytes.len() < HEADER.size {
        return Err(too_short());
    }
    let found = |field: &Field| {
        bytes
            .get(field.offset..field.offset + field.kind.size())
            .unwrap_or_default()
    };
    if found(&SIGNATURE_FIELD) != SIGNATURE {
        return Err(Refused::Signature {
            found: found(&SIGNATURE_FIELD).to_vec(),
        });
    }
    if found(&VERSION_FIELD) != VERSION {
        return Err(Refused::Version {
            found: found(&VERSION_FIELD).to_vec(),
        });
    }
    let header = |field: &Field| uint(bytes, 0, field).ok_or_else(too_short);

    let mut diagnostics = Vec::new();
    let abilities = {
        let (offset, count) = (header(&ABILITIES_OFFSET)?, header(&ABILITIES_COUNT)?);
        let end = count
            .checked_mul(ABILITY.size)
            .and_then(|size| size.checked_add(offset));
        match end {
            _ if count == 0 && IGNORE_OFFSET_OF_EMPTY_SECTION => SectionState::Readable { offset, count },
            Some(end) if end <= bytes.len() => SectionState::Readable { offset, count },
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::SectionOutsideFile,
                    Some(section_path(SectionId::Abilities)),
                    format!(
                        "{count} abilities of {:#x} bytes at {offset:#x} extend past the end of the file ({:#x})",
                        ABILITY.size,
                        bytes.len()
                    ),
                ));
                SectionState::Unreadable
            }
        }
    };
    let effects = {
        let offset = header(&EFFECTS_OFFSET)?;
        match bytes.len().checked_sub(offset) {
            None => {
                diagnostics.push(Diagnostic::error(
                    Code::SectionOutsideFile,
                    Some(section_path(SectionId::Effects)),
                    format!(
                        "effects offset {offset:#x} is past the end of the file ({:#x})",
                        bytes.len()
                    ),
                ));
                SectionState::Unreadable
            }
            Some(rest) if rest % EFFECT.size != 0 => {
                diagnostics.push(Diagnostic::error(
                    Code::EffectsMisaligned,
                    Some(section_path(SectionId::Effects)),
                    format!(
                        "{rest} bytes from the effects offset {offset:#x} to the end of the file are not a multiple of {:#x}",
                        EFFECT.size
                    ),
                ));
                SectionState::Unreadable
            }
            Some(rest) => SectionState::Readable {
                offset,
                count: rest / EFFECT.size,
            },
        }
    };

    if let SectionState::Readable {
        count: effect_count, ..
    } = effects
    {
        let header_path = Path {
            section: SectionId::Header,
            index: None,
            field: Some(HEADER_EFFECTS_INDEX.name),
        };
        let mut owners = vec![(0, header_path, &HEADER_EFFECTS_INDEX, &HEADER_EFFECTS_COUNT)];
        if let SectionState::Readable { offset, count } = abilities {
            owners.extend((0..count).map(|i| {
                let path = Path {
                    section: SectionId::Abilities,
                    index: Some(i),
                    field: Some(ABILITY_EFFECTS_INDEX.name),
                };
                (
                    offset + i * ABILITY.size,
                    path,
                    &ABILITY_EFFECTS_INDEX,
                    &ABILITY_EFFECTS_COUNT,
                )
            }));
        }
        for (base, path, index_field, count_field) in owners {
            if let (Some(index), Some(count)) = (uint(bytes, base, index_field), uint(bytes, base, count_field))
                && index + count > effect_count
            {
                diagnostics.push(Diagnostic::error(
                    Code::EffectRangeOutsideList,
                    Some(path),
                    format!(
                        "effects {index}..{} past the {effect_count} effects of the file",
                        index + count
                    ),
                ));
            }
        }
    }
    Ok((
        Doc {
            bytes: bytes.to_vec(),
            abilities,
            effects,
        },
        diagnostics,
    ))
}

impl Doc {
    /// The file's bytes, as decoded and as changed by setters.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Where the abilities lie.
    #[must_use]
    pub const fn abilities(&self) -> SectionState {
        self.abilities
    }

    /// Where the effects lie.
    #[must_use]
    pub const fn effects(&self) -> SectionState {
        self.effects
    }

    /// Whether structure operations may run: every section was readable.
    #[must_use]
    pub fn structure_editable(&self) -> bool {
        self.abilities != SectionState::Unreadable && self.effects != SectionState::Unreadable
    }

    /// Reads a field of a record.
    ///
    /// # Errors
    ///
    /// A diagnostic when the record or the field does not exist, or the record's section is unreadable.
    pub fn get(&self, place: Place, name: &str) -> Result<Value, Diagnostic> {
        let (base, field, path) = self.locate(place, name)?;
        let at = base + field.offset;
        let value = match field.kind {
            Kind::Int(int) => int.read(&self.bytes, at).map(Value::Int),
            Kind::Chars(n) => self.bytes.get(at..at + n).map(|raw| {
                let end = raw.iter().position(|&byte| byte == 0).unwrap_or(n);
                Value::Chars(raw.iter().take(end).copied().collect())
            }),
            Kind::Array { element, count } => (0..count)
                .map(|i| element.read(&self.bytes, at + i * element.size()))
                .collect::<Option<_>>()
                .map(Value::Ints),
        };
        value.ok_or_else(|| outside(path))
    }

    /// Writes a field of a record, after checking it may be set and the value fits; a refused value changes
    /// nothing. A string field takes up to its width of printable ASCII without spaces, NUL-padded on write; an
    /// empty one clears it.
    ///
    /// # Errors
    ///
    /// A diagnostic when the field cannot be addressed, is structure or identity, or the value does not fit it.
    pub fn set(&mut self, place: Place, name: &str, value: &Value) -> Result<(), Diagnostic> {
        let (base, field, path) = self.locate(place, name)?;
        let refuse = |code, message: String| Err(Diagnostic::error(code, Some(path), message));
        if field.role != Role::Data {
            return refuse(Code::ReadOnly, format!("{name} is {:?} and cannot be set", field.role));
        }
        let at = base + field.offset;
        match (field.kind, value) {
            (Kind::Int(int), &Value::Int(v)) => {
                check_range(int, v).or_else(|message| refuse(Code::OutOfRange, format!("{name}: {message}")))?;
                int.write(&mut self.bytes, at, v).ok_or_else(|| outside(path))
            }
            (Kind::Chars(n), Value::Chars(text)) => {
                if text.len() > n || !text.iter().all(|byte| (0x21..=0x7e).contains(byte)) {
                    return refuse(
                        Code::Charset,
                        format!(
                            "{name} = {:?} is not up to {n} printable ASCII bytes",
                            text.escape_ascii().to_string()
                        ),
                    );
                }
                let target = self.bytes.get_mut(at..at + n).ok_or_else(|| outside(path))?;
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
                        .write(&mut self.bytes, at + i * element.size(), v)
                        .ok_or_else(|| outside(path))?;
                }
                Ok(())
            }
            (kind, value) => refuse(Code::WrongKind, format!("{name} is {kind:?}, got {value:?}")),
        }
    }

    /// The byte offset of a record and the path naming `field` in it.
    fn record(&self, place: Place, field: &'static str) -> Result<(usize, Path), Diagnostic> {
        let (section, state, record, index) = match place {
            Place::Header => {
                return Ok((
                    0,
                    Path {
                        section: SectionId::Header,
                        index: None,
                        field: Some(field),
                    },
                ));
            }
            Place::Ability(i) => (SectionId::Abilities, self.abilities, &ABILITY, i),
            Place::Effect(i) => (SectionId::Effects, self.effects, &EFFECT, i),
        };
        let path = Path {
            section,
            index: Some(index),
            field: Some(field),
        };
        match state {
            SectionState::Readable { offset, count } if index < count => Ok((offset + index * record.size, path)),
            SectionState::Readable { count, .. } => Err(Diagnostic::error(
                Code::IndexOutOfRange,
                Some(path),
                format!("{section:?} has {count} records, no record {index}"),
            )),
            SectionState::Unreadable => Err(Diagnostic::error(
                Code::SectionUnreadable,
                Some(path),
                format!("{section:?} could not be read"),
            )),
        }
    }

    fn locate(&self, place: Place, name: &str) -> Result<(usize, &'static Field, Path), Diagnostic> {
        let record: &Struct = match place {
            Place::Header => &HEADER,
            Place::Ability(_) => &ABILITY,
            Place::Effect(_) => &EFFECT,
        };
        let field = record.field(name).ok_or_else(|| {
            Diagnostic::error(
                Code::UnknownField,
                None,
                format!("the {} record has no field {name:?}", record.name),
            )
        })?;
        let (base, path) = self.record(place, field.name)?;
        Ok((base, field, path))
    }
}

fn section_path(section: SectionId) -> Path {
    Path {
        section,
        index: None,
        field: None,
    }
}

/// An unsigned field of the record at `base`, or `None` when it does not fit in `bytes`.
fn uint(bytes: &[u8], base: usize, field: &Field) -> Option<usize> {
    let Kind::Int(int) = field.kind else { return None };
    usize::try_from(int.read(bytes, base + field.offset)?).ok()
}

fn check_range(int: Int, value: i64) -> Result<(), String> {
    let (lo, hi) = int.range();
    if (lo..=hi).contains(&value) {
        Ok(())
    } else {
        Err(format!("{value} is outside {int:?} [{lo}, {hi}]"))
    }
}

/// A read or write past the end of a section that decode found readable: the tables and the bytes disagree.
fn outside(path: Path) -> Diagnostic {
    Diagnostic::error(
        Code::SectionOutsideFile,
        Some(path),
        "the field lies past the end of the file".to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::tables::{EXPORT_BODY_SHA256, EXPORT_HASH};

    #[test]
    fn export_hash_covers_the_export_body() {
        assert_eq!(EXPORT_HASH, EXPORT_BODY_SHA256);
    }
}
