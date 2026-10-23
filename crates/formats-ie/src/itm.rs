//! ITM v1: a tolerant decoder, and field access by name over the decoded document.
//!
//! Layout, as the TypeScript parser reads it: a fixed header, the ability records at the header's abilities offset
//! (count from the header), then the effect records from the header's effects offset to the end of the file. The
//! header and each ability own a range of that flat effect list.

use std::fmt;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::json;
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

/// The owner of a range of the flat effect list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The header's equipping effects, which apply while the item is equipped.
    Equipping,
    /// Ability `n`.
    Ability(usize),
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

    /// Encodes the document in canonical layout: header, abilities, effects, with the abilities offset and count
    /// and the effects offset recomputed. Every other byte is copied as decoded or set, which is what the
    /// TypeScript writer produces by re-emitting every field it read.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, or the abilities do not fit their count field.
    pub fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        self.parts()?.assemble()
    }

    /// Removes ability `index` and the effects it owns, then re-derives every ability's effect range as a running
    /// offset after the equipping effects. The document is re-laid out canonically.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the ability does not exist, or the effect ranges left would not
    /// tile the effect list; the document is then unchanged.
    pub fn remove_ability(&mut self, index: usize) -> Result<(), Diagnostic> {
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            if index >= ranges.abilities.len() {
                return Err(no_record(SectionId::Abilities, index, ranges.abilities.len()));
            }
            let (start, count) = ranges.abilities.remove(index);
            // Out-of-list bounds clamp, as the TypeScript slice does; the partition check below refuses the result.
            let effects = parts.effect_count();
            let (from, to) = (
                clamp(start, effects),
                clamp(start + count, effects).max(clamp(start, effects)),
            );
            parts.effects.drain(from * EFFECT.size..to * EFFECT.size);
            parts.abilities.drain(index * ABILITY.size..(index + 1) * ABILITY.size);
            let mut running = ranges.equipping.1;
            ranges.equipping.0 = 0;
            for ability in &mut ranges.abilities {
                ability.0 = running;
                running += ability.1;
            }
            parts.store(&ranges)
        })
    }

    /// Removes effect `index` of the flat list from the range that owns it: the owner's count drops by one and every
    /// other range starting at or after it moves down by one. The document is re-laid out canonically.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the effect does not exist or no range owns it, or the ranges left
    /// would not tile the effect list; the document is then unchanged.
    pub fn remove_effect(&mut self, index: usize) -> Result<(), Diagnostic> {
        self.edit(|parts| {
            let effects = parts.effect_count();
            if index >= effects {
                return Err(no_record(SectionId::Effects, index, effects));
            }
            let mut ranges = parts.ranges()?;
            let owner = ranges
                .owner_of(index)
                .ok_or_else(|| partition_error(format!("effect {index} is owned by no range")))?;
            parts.effects.drain(index * EFFECT.size..(index + 1) * EFFECT.size);
            ranges.shift(owner, as_i64(index), -1, effects - 1);
            parts.store(&ranges)
        })
    }

    /// Appends a zeroed effect to the end of `owner`'s range: the owner's count grows by one and every other range
    /// starting at or after it moves up by one. Returns the new effect's index in the flat list. The document is
    /// re-laid out canonically.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the owner does not exist, or the ranges would not tile the effect
    /// list; the document is then unchanged.
    pub fn add_effect(&mut self, owner: Owner) -> Result<usize, Diagnostic> {
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let (start, count) = match owner {
                Owner::Equipping => ranges.equipping,
                Owner::Ability(i) => *ranges
                    .abilities
                    .get(i)
                    .ok_or_else(|| no_record(SectionId::Abilities, i, ranges.abilities.len()))?,
            };
            let effects = parts.effect_count();
            let at = start + count;
            // Past the list, the zeroed effect lands at its end, as the TypeScript splice puts it.
            let splice = clamp(at, effects) * EFFECT.size;
            parts
                .effects
                .splice(splice..splice, std::iter::repeat_n(0, EFFECT.size));
            ranges.shift(owner, at, 1, effects + 1);
            parts.store(&ranges)?;
            Ok(clamp(at, effects))
        })
    }

    /// Every finding about the document as it stands: the structural checks decode runs, as errors, and the value
    /// checks the spec declares, as warnings: a closed enum's membership, else a field's domain. No check on the
    /// derived offset and count fields: encode recomputes them.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut found = match decode(&self.bytes) {
            Ok((_, diagnostics)) => diagnostics,
            Err(refused) => return vec![Diagnostic::error(Code::NotFormat, None, refused.to_string())],
        };
        let mut records = vec![(Place::Header, &HEADER)];
        if let SectionState::Readable { count, .. } = self.abilities {
            records.extend((0..count).map(|i| (Place::Ability(i), &ABILITY)));
        }
        if let SectionState::Readable { count, .. } = self.effects {
            records.extend((0..count).map(|i| (Place::Effect(i), &EFFECT)));
        }
        for (place, record) in records {
            for field in record
                .fields
                .iter()
                .filter(|f| f.closed_enum.is_some() || f.domain.is_some())
            {
                let Ok(Value::Int(value)) = self.get(place, field.name) else {
                    continue;
                };
                let path = self.record(place, field.name).ok().map(|(_, path)| path);
                if let Some(allowed) = field.closed_enum {
                    if allowed.binary_search(&value).is_err() {
                        found.push(Diagnostic::warning(
                            Code::EnumUnknown,
                            path,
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
                        path,
                        format!("{} = {value} is outside its domain [{lo}, {hi}]", field.name),
                    ));
                }
            }
        }
        found
    }

    /// The document as compact JSON: every record's fields by name in wire order (a string field as its bytes up to
    /// the first NUL), an unreadable section as `null`, then `diagnostics`.
    #[must_use]
    pub fn to_json(&self, diagnostics: &[Diagnostic]) -> String {
        let mut out = String::from("{\"header\":");
        self.push_record(&mut out, Place::Header, &HEADER);
        out.push_str(",\"abilities\":");
        self.push_section(&mut out, self.abilities, &ABILITY, Place::Ability);
        out.push_str(",\"effects\":");
        self.push_section(&mut out, self.effects, &EFFECT, Place::Effect);
        out.push_str(",\"diagnostics\":[");
        for (i, diagnostic) in diagnostics.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let severity = match diagnostic.severity {
                crate::diagnostic::Severity::Error => "error",
                crate::diagnostic::Severity::Warning => "warning",
            };
            out.push_str(&format!(
                "{{\"severity\":\"{severity}\",\"code\":\"{}\",\"message\":",
                diagnostic.code.as_str()
            ));
            json::push_str(&mut out, &diagnostic.message);
            out.push('}');
        }
        out.push_str("]}");
        out
    }

    fn push_section(&self, out: &mut String, state: SectionState, record: &Struct, place: fn(usize) -> Place) {
        let SectionState::Readable { count, .. } = state else {
            out.push_str("null");
            return;
        };
        out.push('[');
        for i in 0..count {
            if i > 0 {
                out.push(',');
            }
            self.push_record(out, place(i), record);
        }
        out.push(']');
    }

    fn push_record(&self, out: &mut String, place: Place, record: &Struct) {
        out.push('{');
        for (i, field) in record.fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            json::push_str(out, field.name);
            out.push(':');
            // The record lies inside a readable section, so every field reads; `null` would show a table mismatch.
            match self.get(place, field.name) {
                Ok(Value::Int(v)) => out.push_str(&v.to_string()),
                Ok(Value::Chars(bytes)) => json::push_bytes_as_string(out, &bytes),
                Ok(Value::Ints(values)) => {
                    let joined: Vec<String> = values.iter().map(i64::to_string).collect();
                    out.push_str(&format!("[{}]", joined.join(",")));
                }
                Err(_) => out.push_str("null"),
            }
        }
        out.push('}');
    }

    /// Runs a structure operation on the canonical parts and keeps its result only when it succeeds.
    fn edit<T>(&mut self, op: impl FnOnce(&mut Parts) -> Result<T, Diagnostic>) -> Result<T, Diagnostic> {
        let mut parts = self.parts()?;
        let result = op(&mut parts)?;
        let bytes = parts.assemble()?;
        let (abilities, effects) = (parts.ability_count(), parts.effect_count());
        self.bytes = bytes;
        self.abilities = SectionState::Readable {
            offset: HEADER.size,
            count: abilities,
        };
        self.effects = SectionState::Readable {
            offset: HEADER.size + abilities * ABILITY.size,
            count: effects,
        };
        Ok(result)
    }

    /// The header, ability and effect records, copied out of the file.
    fn parts(&self) -> Result<Parts, Diagnostic> {
        let unreadable = |section| {
            Diagnostic::error(
                Code::SectionUnreadable,
                Some(section_path(section)),
                format!("{section:?} could not be read, so the file cannot be re-laid out"),
            )
        };
        let SectionState::Readable {
            offset: abilities_at,
            count: abilities,
        } = self.abilities
        else {
            return Err(unreadable(SectionId::Abilities));
        };
        let SectionState::Readable {
            offset: effects_at,
            count: effects,
        } = self.effects
        else {
            return Err(unreadable(SectionId::Effects));
        };
        // An empty section has no bytes wherever its stored offset points, past the end of the file included.
        let slice = |from: usize, len: usize, section| {
            if len == 0 {
                return Ok(Vec::new());
            }
            self.bytes
                .get(from..from + len)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| outside(section_path(section)))
        };
        Ok(Parts {
            header: slice(0, HEADER.size, SectionId::Header)?,
            abilities: slice(abilities_at, abilities * ABILITY.size, SectionId::Abilities)?,
            effects: slice(effects_at, effects * EFFECT.size, SectionId::Effects)?,
        })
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

/// The records of a readable document, in canonical order.
#[derive(Debug)]
struct Parts {
    header: Vec<u8>,
    abilities: Vec<u8>,
    effects: Vec<u8>,
}

impl Parts {
    fn ability_count(&self) -> usize {
        self.abilities.len() / ABILITY.size
    }

    fn effect_count(&self) -> usize {
        self.effects.len() / EFFECT.size
    }

    /// The effect ranges as signed numbers, so an edit's arithmetic can be checked before it is stored.
    fn ranges(&self) -> Result<Ranges, Diagnostic> {
        let read =
            |record: &[u8], field: &Field, path: Path| uint(record, 0, field).map(as_i64).ok_or_else(|| outside(path));
        let header = section_path(SectionId::Header);
        let equipping = (
            read(&self.header, &HEADER_EFFECTS_INDEX, header)?,
            read(&self.header, &HEADER_EFFECTS_COUNT, header)?,
        );
        let abilities = self
            .abilities
            .chunks_exact(ABILITY.size)
            .enumerate()
            .map(|(i, record)| {
                let path = Path {
                    section: SectionId::Abilities,
                    index: Some(i),
                    field: None,
                };
                Ok((
                    read(record, &ABILITY_EFFECTS_INDEX, path)?,
                    read(record, &ABILITY_EFFECTS_COUNT, path)?,
                ))
            })
            .collect::<Result<_, Diagnostic>>()?;
        Ok(Ranges { equipping, abilities })
    }

    /// Checks the ranges tile the effect list, then writes them into the header and ability records.
    fn store(&mut self, ranges: &Ranges) -> Result<(), Diagnostic> {
        ranges.check(self.effect_count())?;
        put(&mut self.header, &HEADER_EFFECTS_INDEX, ranges.equipping.0)?;
        put(&mut self.header, &HEADER_EFFECTS_COUNT, ranges.equipping.1)?;
        for (record, &(start, count)) in self.abilities.chunks_exact_mut(ABILITY.size).zip(&ranges.abilities) {
            put(record, &ABILITY_EFFECTS_INDEX, start)?;
            put(record, &ABILITY_EFFECTS_COUNT, count)?;
        }
        Ok(())
    }

    /// The file: header, abilities, effects, with the abilities offset and count and the effects offset recomputed.
    fn assemble(&self) -> Result<Vec<u8>, Diagnostic> {
        let mut bytes = [self.header.as_slice(), &self.abilities, &self.effects].concat();
        put(&mut bytes, &ABILITIES_OFFSET, as_i64(HEADER.size))?;
        put(&mut bytes, &ABILITIES_COUNT, as_i64(self.ability_count()))?;
        put(&mut bytes, &EFFECTS_OFFSET, as_i64(HEADER.size + self.abilities.len()))?;
        Ok(bytes)
    }
}

/// The effect ranges, `(start, count)` each: the equipping range, then one per ability.
#[derive(Debug)]
struct Ranges {
    equipping: (i64, i64),
    abilities: Vec<(i64, i64)>,
}

impl Ranges {
    fn all(&self) -> impl Iterator<Item = (Owner, (i64, i64))> + '_ {
        std::iter::once((Owner::Equipping, self.equipping)).chain(
            self.abilities
                .iter()
                .enumerate()
                .map(|(i, &range)| (Owner::Ability(i), range)),
        )
    }

    /// The first range, equipping before abilities, that owns effect `index`.
    fn owner_of(&self, index: usize) -> Option<Owner> {
        let index = as_i64(index);
        self.all()
            .find(|&(_, (start, count))| count > 0 && (start..start + count).contains(&index))
            .map(|(owner, _)| owner)
    }

    /// Records `delta` effects inserted or removed at `at` in `owner`'s range: the owner's count absorbs the change,
    /// and every other range starting at or after `at` moves by `delta`. An empty range owns no effect, so its start
    /// is kept inside the new list rather than driven past either end.
    fn shift(&mut self, owner: Owner, at: i64, delta: i64, effects: usize) {
        let effects = as_i64(effects);
        let move_range = |range: &mut (i64, i64), is_owner: bool| {
            if is_owner {
                range.1 += delta;
                return;
            }
            let shifted = if range.0 >= at { range.0 + delta } else { range.0 };
            range.0 = if range.1 > 0 {
                shifted
            } else {
                shifted.clamp(0, effects)
            };
        };
        move_range(&mut self.equipping, owner == Owner::Equipping);
        for (i, range) in self.abilities.iter_mut().enumerate() {
            move_range(range, owner == Owner::Ability(i));
        }
    }

    /// Every effect owned by exactly one range, the populated ranges tiling the list in owner order.
    fn check(&self, effects: usize) -> Result<(), Diagnostic> {
        let n = as_i64(effects);
        let mut issues = Vec::new();
        let mut owners = vec![0_u32; effects];
        let mut expected_start = 0;
        for (owner, (start, count)) in self.all() {
            if start < 0 || count < 0 {
                issues.push(format!("{owner:?} has start {start} and count {count}"));
                continue;
            }
            if count == 0 {
                continue;
            }
            if start + count > n {
                issues.push(format!(
                    "{owner:?} effects {start}..{} run past the {n} effects",
                    start + count
                ));
            }
            for k in start..(start + count).min(n) {
                if let Some(slot) = usize::try_from(k).ok().and_then(|k| owners.get_mut(k)) {
                    *slot += 1;
                }
            }
            if start != expected_start {
                issues.push(format!(
                    "{owner:?} starts at {start}, the previous range ends at {expected_start}"
                ));
            }
            expected_start = start + count;
        }
        for (k, &claims) in owners.iter().enumerate() {
            match claims {
                1 => {}
                0 => issues.push(format!("effect {k} is owned by no range")),
                _ => issues.push(format!("effect {k} is owned by {claims} ranges")),
            }
        }
        if issues.is_empty() {
            Ok(())
        } else {
            Err(partition_error(issues.join("; ")))
        }
    }
}

fn partition_error(message: String) -> Diagnostic {
    Diagnostic::error(Code::EffectPartition, None, message)
}

fn no_record(section: SectionId, index: usize, count: usize) -> Diagnostic {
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

/// Writes an integer field of a record, refusing a value its codec cannot hold.
fn put(record: &mut [u8], field: &Field, value: i64) -> Result<(), Diagnostic> {
    let too_large = |message: String| Diagnostic::error(Code::TooLarge, None, format!("{}: {message}", field.name));
    let Kind::Int(int) = field.kind else {
        return Err(too_large("not an integer field".to_owned()));
    };
    check_range(int, value).map_err(too_large)?;
    int.write(record, field.offset, value)
        .ok_or_else(|| too_large("past the end of the record".to_owned()))
}

/// A list index as a signed number. Lists here hold far fewer than `i64::MAX` records, as each record has bytes.
fn as_i64(index: usize) -> i64 {
    i64::try_from(index).unwrap_or(i64::MAX)
}

/// A signed range bound held to `0..=len`, as a JavaScript `slice` holds its arguments.
fn clamp(at: i64, len: usize) -> usize {
    usize::try_from(at.max(0)).map_or(len, |at| at.min(len))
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
