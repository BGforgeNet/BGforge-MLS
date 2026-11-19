//! Header and ability records owning ranges of a flat v1 effect list.
//!
//! Layout: a fixed header, the ability records at the header's abilities offset
//! (count from the header), then the effect records from the header's effects offset to the end of the file. The
//! header and each ability own a range of that flat effect list.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::json;
use crate::record::{self, as_i64, no_record, outside, put, section_path, uint};
use crate::table::{Field, Struct};

pub use crate::record::Value;

pub(crate) mod effects {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/effect_tables.rs"));
}

/// The wire layout shared by ITM, SPL and v1 CRE effects.
#[must_use]
pub fn effect_v1_layout() -> &'static Struct {
    &effects::V1
}

/// The wire layout shared by EFF bodies and v2 CRE effects, relative to the effect body.
#[must_use]
pub fn effect_v2_layout() -> &'static Struct {
    &effects::V2
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Tables {
    pub id: &'static str,
    pub label: &'static str,
    pub header: &'static Struct,
    pub ability: &'static Struct,
    pub effect: &'static Struct,
    pub signature: &'static [u8],
    pub version: &'static [u8],
    pub signature_field: Field,
    pub version_field: Field,
    pub abilities_offset: Field,
    pub abilities_count: Field,
    pub effects_offset: Field,
    pub header_effects_index: Field,
    pub header_effects_count: Field,
    pub ability_effects_index: Field,
    pub ability_effects_count: Field,
}

/// Why decode refused the bytes as a file of the requested format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A creature's effect selector is neither v1 nor v2.
    EffectVersion {
        /// The selector read from the header.
        found: i64,
    },
    /// Fewer bytes than the header.
    TooShort {
        /// The format name.
        format: &'static str,
        /// Bytes given.
        len: usize,
        /// Header size.
        need: usize,
    },
    /// The first four bytes are not the document signature.
    Signature {
        /// The expected signature.
        expected: &'static [u8],
        /// The bytes found.
        found: Vec<u8>,
    },
    /// The version is not V1.
    Version {
        /// The expected version.
        expected: &'static [u8],
        /// The bytes found.
        found: Vec<u8>,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EffectVersion { found } => write!(f, "effect version {found}, expected 0 or 1"),
            Self::TooShort { format, len, need } => write!(f, "{len} bytes, the {format} header needs {need}"),
            Self::Signature { found, expected } => {
                write!(
                    f,
                    "signature {:?}, expected {:?}",
                    found.escape_ascii().to_string(),
                    expected.escape_ascii().to_string()
                )
            }
            Self::Version { found, expected } => {
                write!(
                    f,
                    "version {:?}, expected {:?}",
                    found.escape_ascii().to_string(),
                    expected.escape_ascii().to_string()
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
    /// The header's effects: equipping effects for items, casting effects for spells.
    Equipping,
    /// Ability `n`.
    Ability(usize),
}

/// A section in host order: header, abilities, then effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionInfo {
    /// Which section.
    pub id: SectionId,
    /// Size of one record in bytes.
    pub record_size: usize,
}

/// The sections in host order: the header (one record), then the topology's sections.
#[must_use]
pub(crate) fn sections(tables: &Tables) -> [SectionInfo; 3] {
    [
        SectionInfo {
            id: SectionId::Header,
            record_size: tables.header.size,
        },
        SectionInfo {
            id: SectionId::Abilities,
            record_size: tables.ability.size,
        },
        SectionInfo {
            id: SectionId::Effects,
            record_size: tables.effect.size,
        },
    ]
}

/// A decoded document: the file's bytes, with where each section lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    tables: &'static Tables,
    bytes: Vec<u8>,
    abilities: SectionState,
    effects: SectionState,
}

/// Constructs a document from boundary field values, in section order (header, abilities, effects).
/// An empty section list creates an empty document. Missing fields are zero, except the signature and version.
/// Raw string bytes and effect ownership are preserved; section offsets and the ability count are derived.
///
/// # Errors
///
/// Refuses an invalid section shape, unknown field, wrong value kind, value outside its wire width, invalid
/// identity, or a document larger than the document construction budget (256 KiB).
pub(crate) fn create(
    tables: &'static Tables,
    sections: &[Vec<BTreeMap<String, Value>>],
) -> Result<Vec<u8>, Diagnostic> {
    let invalid = |message: &str| Diagnostic::error(Code::WrongKind, None, message.to_owned());
    if !sections.is_empty() && (sections.len() != 3 || sections[0].len() != 1) {
        return Err(invalid("expected one header and abilities and effects sections"));
    }
    let layouts = [
        (tables.header, SectionId::Header),
        (tables.ability, SectionId::Abilities),
        (tables.effect, SectionId::Effects),
    ];
    let mut total = 0usize;
    for (i, (layout, _)) in layouts.iter().enumerate() {
        let count = sections.get(i).map_or(usize::from(i == 0), Vec::len);
        total = count
            .checked_mul(layout.size)
            .and_then(|n| total.checked_add(n))
            .filter(|&n| n <= 256 * 1024)
            .ok_or_else(|| Diagnostic::error(Code::TooLarge, None, format!("{} exceeds 256 KiB", tables.label)))?;
    }
    let mut records = [vec![0; tables.header.size], Vec::new(), Vec::new()];
    records[0][tables.signature_field.offset..tables.signature_field.offset + tables.signature.len()]
        .copy_from_slice(tables.signature);
    records[0][tables.version_field.offset..tables.version_field.offset + tables.version.len()]
        .copy_from_slice(tables.version);
    for (i, (layout, section)) in layouts.iter().enumerate() {
        let Some(rows) = sections.get(i) else { continue };
        records[i].resize(rows.len() * layout.size, 0);
        for (index, row) in rows.iter().enumerate() {
            for (name, value) in row {
                let field = layout
                    .fields
                    .iter()
                    .find(|field| field.name == name)
                    .ok_or_else(|| Diagnostic::error(Code::UnknownField, None, format!("unknown field {name}")))?;
                let path = Path {
                    section: *section,
                    index: (i != 0).then_some(index),
                    field: Some(field.name),
                };
                record::restore(&mut records[i], index * layout.size, field, value, path)?;
            }
        }
    }
    let [header, abilities, effects] = records;
    let bytes = Parts {
        tables,
        header,
        abilities,
        effects,
    }
    .assemble()?;
    decode(tables, &bytes).map_err(|error| Diagnostic::error(Code::NotFormat, None, error.to_string()))?;
    Ok(bytes)
}

/// Decodes a document v1 file. Refuses only bytes that are not one (wrong signature or version, shorter than the
/// header); any other fault becomes a diagnostic, and a section that lies outside the file is marked unreadable.
///
/// # Errors
///
/// [`Refused`] when the signature or the version does not match, or the bytes are shorter than the header.
pub(crate) fn decode(tables: &'static Tables, bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    let too_short = || Refused::TooShort {
        format: tables.label,
        len: bytes.len(),
        need: tables.header.size,
    };
    if bytes.len() < tables.header.size {
        return Err(too_short());
    }
    let found = |field: &Field| {
        bytes
            .get(field.offset..field.offset + field.kind.size())
            .unwrap_or_default()
    };
    if found(&tables.signature_field) != tables.signature {
        return Err(Refused::Signature {
            expected: tables.signature,
            found: found(&tables.signature_field).to_vec(),
        });
    }
    if found(&tables.version_field) != tables.version {
        return Err(Refused::Version {
            expected: tables.version,
            found: found(&tables.version_field).to_vec(),
        });
    }
    let header = |field: &Field| uint(bytes, 0, field).ok_or_else(too_short);

    let mut diagnostics = Vec::new();
    let abilities = {
        let (offset, count) = (header(&tables.abilities_offset)?, header(&tables.abilities_count)?);
        let end = count
            .checked_mul(tables.ability.size)
            .and_then(|size| size.checked_add(offset));
        match end {
            Some(end) if end <= bytes.len() => SectionState::Readable { offset, count },
            // A section with no records is never read, so its offset cannot make it unreadable; shipped files
            // store such an offset past the end, and the engine loads them. Reported, since no writer produces it.
            _ if count == 0 => {
                diagnostics.push(Diagnostic::warning(
                    Code::EmptySectionOffsetOutsideFile,
                    Some(section_path(SectionId::Abilities)),
                    format!(
                        "the empty abilities section stores offset {offset:#x}, past the end of the file ({:#x})",
                        bytes.len()
                    ),
                ));
                SectionState::Readable { offset, count }
            }
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::SectionOutsideFile,
                    Some(section_path(SectionId::Abilities)),
                    format!(
                        "{count} abilities of {:#x} bytes at {offset:#x} extend past the end of the file ({:#x})",
                        tables.ability.size,
                        bytes.len()
                    ),
                ));
                SectionState::Unreadable
            }
        }
    };
    let effects = {
        let offset = header(&tables.effects_offset)?;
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
            Some(rest) if rest % tables.effect.size != 0 => {
                diagnostics.push(Diagnostic::error(
                    Code::EffectsMisaligned,
                    Some(section_path(SectionId::Effects)),
                    format!(
                        "{rest} bytes from the effects offset {offset:#x} to the end of the file are not a multiple of {:#x}",
                        tables.effect.size
                    ),
                ));
                SectionState::Unreadable
            }
            Some(rest) => SectionState::Readable {
                offset,
                count: rest / tables.effect.size,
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
            field: Some(tables.header_effects_index.name),
        };
        let mut owners = vec![(
            0,
            header_path,
            &tables.header_effects_index,
            &tables.header_effects_count,
        )];
        if let SectionState::Readable { offset, count } = abilities {
            owners.extend((0..count).map(|i| {
                let path = Path {
                    section: SectionId::Abilities,
                    index: Some(i),
                    field: Some(tables.ability_effects_index.name),
                };
                (
                    offset + i * tables.ability.size,
                    path,
                    &tables.ability_effects_index,
                    &tables.ability_effects_count,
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
            tables,
            bytes: bytes.to_vec(),
            abilities,
            effects,
        },
        diagnostics,
    ))
}

impl Doc {
    /// The format these tables describe.
    #[must_use]
    pub const fn format(&self) -> &'static str {
        self.tables.id
    }

    pub(crate) const fn label(&self) -> &'static str {
        self.tables.label
    }

    /// The fixed record sizes in host section order.
    #[must_use]
    pub fn sections(&self) -> [SectionInfo; 3] {
        sections(self.tables)
    }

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

    /// The effect range each owner stores, as `(owner, start, count)`: the header's equipping range, then each
    /// ability's while the abilities are readable. The values are as stored, whether or not they tile the list.
    #[must_use]
    pub fn effect_ranges(&self) -> Vec<(Owner, usize, usize)> {
        let tables = self.tables;
        let read = |owner, base, index: &Field, count: &Field| {
            Some((owner, uint(&self.bytes, base, index)?, uint(&self.bytes, base, count)?))
        };
        // The header lies inside the file, as decode refuses anything shorter, and so does every record of a
        // readable section: neither read can miss.
        let mut ranges: Vec<_> = read(
            Owner::Equipping,
            0,
            &tables.header_effects_index,
            &tables.header_effects_count,
        )
        .into_iter()
        .collect();
        if let SectionState::Readable { offset, count } = self.abilities {
            ranges.extend((0..count).filter_map(|i| {
                read(
                    Owner::Ability(i),
                    offset + i * tables.ability.size,
                    &tables.ability_effects_index,
                    &tables.ability_effects_count,
                )
            }));
        }
        ranges
    }

    /// Reads a field of a record.
    ///
    /// # Errors
    ///
    /// A diagnostic when the record or the field does not exist, or the record's section is unreadable.
    pub fn get(&self, place: Place, name: &str) -> Result<Value, Diagnostic> {
        let (base, field, path) = self.locate(place, name)?;
        record::read(&self.bytes, base, field).ok_or_else(|| outside(path))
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
        record::write(&mut self.bytes, base, field, value, path)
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
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            if index >= ranges.abilities.len() {
                return Err(no_record(SectionId::Abilities, index, ranges.abilities.len()));
            }
            // Out-of-list bounds clamp, as the TypeScript slice does; the partition check below refuses the result.
            let run = span(ranges.abilities.remove(index), parts.effect_count());
            parts
                .effects
                .drain(run.start * tables.effect.size..run.end * tables.effect.size);
            parts
                .abilities
                .drain(index * tables.ability.size..(index + 1) * tables.ability.size);
            ranges.relink();
            parts.store(&ranges)
        })
    }

    /// Inserts a zeroed ability at position `at` (the ability count appends it) owning no effects: its range
    /// starts where the previous ability's ends, after the equipping effects for the first. Every ability's range
    /// is then re-derived as a running offset, as [`Doc::remove_ability`] does. Returns `at`. The TypeScript
    /// editor's add and insert instead seed the new ability with one zeroed effect.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, `at` is past the ability count, the abilities would not fit their
    /// count field, or the ranges would not tile the effect list; the document is then unchanged.
    pub fn insert_ability(&mut self, at: usize) -> Result<usize, Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let count = ranges.abilities.len();
            if at > count {
                return Err(no_position(SectionId::Abilities, at, count));
            }
            let offset = at * tables.ability.size;
            parts
                .abilities
                .splice(offset..offset, std::iter::repeat_n(0, tables.ability.size));
            ranges.abilities.insert(at, (0, 0));
            ranges.relink();
            parts.store(&ranges)?;
            Ok(at)
        })
    }

    /// Inserts a copy of ability `index` right after it, with a copy of the effects it owns right after its own,
    /// then re-derives every ability's range as a running offset, as the TypeScript duplicate does. Returns the
    /// copy's index.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the ability does not exist, a count field would overflow, or the
    /// ranges would not tile the effect list; the document is then unchanged.
    pub fn duplicate_ability(&mut self, index: usize) -> Result<usize, Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let range = ranges.range(Owner::Ability(index))?;
            let effects = parts.effect_count();
            let run = span(range, effects);
            let copy = parts.effects[run.start * tables.effect.size..run.end * tables.effect.size].to_vec();
            let at = clamp(range.0 + range.1, effects) * tables.effect.size;
            parts.effects.splice(at..at, copy);
            let after = (index + 1) * tables.ability.size;
            let record = parts.abilities[index * tables.ability.size..after].to_vec();
            parts.abilities.splice(after..after, record);
            ranges.abilities.insert(index + 1, range);
            ranges.relink();
            parts.store(&ranges)?;
            Ok(index + 1)
        })
    }

    /// Moves ability `index` to position `to`. The effects of the abilities between the two positions are laid out
    /// again in the new ability order, then every range is re-derived as a running offset, so the ranges stay a
    /// running tiling after the equipping effects. A move by one is the TypeScript reorder's swap of two adjacent
    /// abilities and their effects.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, either position is past the abilities, or the ranges would not
    /// tile the effect list; the document is then unchanged.
    pub fn move_ability(&mut self, index: usize, to: usize) -> Result<(), Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let count = ranges.abilities.len();
            if let Some(&past) = [index, to].iter().find(|&&i| i >= count) {
                return Err(no_record(SectionId::Abilities, past, count));
            }
            let (lo, hi) = (index.min(to), index.max(to));
            let mut order: Vec<usize> = (lo..=hi).collect();
            if index < to {
                order.rotate_left(1);
            } else {
                order.rotate_right(1);
            }
            // The effects before the first moved ability's and after the last one's stay where they are; between
            // them, each moved ability's effects in its new place. Bounds clamp as the TypeScript slices do.
            let effects = parts.effect_count();
            let (first, last) = (ranges.range(Owner::Ability(lo))?, ranges.range(Owner::Ability(hi))?);
            let bytes = |run: Range<usize>| run.start * tables.effect.size..run.end * tables.effect.size;
            let mut laid = parts.effects[bytes(0..clamp(first.0, effects))].to_vec();
            for &i in &order {
                let run = span(ranges.range(Owner::Ability(i))?, effects);
                laid.extend_from_slice(&parts.effects[bytes(run)]);
            }
            laid.extend_from_slice(&parts.effects[bytes(clamp(last.0 + last.1, effects)..effects)]);
            parts.effects = laid;
            let record: Vec<u8> = parts
                .abilities
                .drain(index * tables.ability.size..(index + 1) * tables.ability.size)
                .collect();
            parts
                .abilities
                .splice(to * tables.ability.size..to * tables.ability.size, record);
            let range = ranges.abilities.remove(index);
            ranges.abilities.insert(to, range);
            ranges.relink();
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
        let tables = self.tables;
        self.edit(|parts| {
            let effects = parts.effect_count();
            if index >= effects {
                return Err(no_record(SectionId::Effects, index, effects));
            }
            let mut ranges = parts.ranges()?;
            let owner = ranges
                .owner_of(index)
                .ok_or_else(|| partition_error(format!("effect {index} is owned by no range")))?;
            parts
                .effects
                .drain(index * tables.effect.size..(index + 1) * tables.effect.size);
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
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let (start, count) = ranges.range(owner)?;
            parts.insert_effect(
                &mut ranges,
                owner,
                start + count,
                std::iter::repeat_n(0, tables.effect.size),
            )
        })
    }

    /// Inserts a zeroed effect at position `at` of `owner`'s range (its count appends, as [`Doc::add_effect`]),
    /// with the same shift of the other ranges. Returns the new effect's index in the flat list. The TypeScript
    /// editor reaches the same bytes by inserting before or after an effect of that owner.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the owner does not exist, `at` is past its count, or the ranges
    /// would not tile the effect list; the document is then unchanged.
    pub fn insert_effect(&mut self, owner: Owner, at: usize) -> Result<usize, Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let mut ranges = parts.ranges()?;
            let (start, count) = ranges.range(owner)?;
            let at = as_i64(at);
            if at > count {
                return Err(Diagnostic::error(
                    Code::IndexOutOfRange,
                    Some(section_path(SectionId::Effects)),
                    format!("{owner:?} owns {count} effects, no position {at} to insert at"),
                ));
            }
            parts.insert_effect(
                &mut ranges,
                owner,
                start + at,
                std::iter::repeat_n(0, tables.effect.size),
            )
        })
    }

    /// Inserts a copy of effect `index` right after it, owned by the range that owns it, with the same shift of the
    /// other ranges as [`Doc::add_effect`]. Returns the copy's index.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the effect does not exist or no range owns it, or the ranges
    /// would not tile the effect list; the document is then unchanged.
    pub fn duplicate_effect(&mut self, index: usize) -> Result<usize, Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let effects = parts.effect_count();
            if index >= effects {
                return Err(no_record(SectionId::Effects, index, effects));
            }
            let mut ranges = parts.ranges()?;
            let owner = ranges
                .owner_of(index)
                .ok_or_else(|| partition_error(format!("effect {index} is owned by no range")))?;
            let copy = parts.effects[index * tables.effect.size..(index + 1) * tables.effect.size].to_vec();
            parts.insert_effect(&mut ranges, owner, as_i64(index + 1), copy)
        })
    }

    /// Moves effect `index` of the flat list to flat position `to` inside the range that owns it; no range changes.
    /// A move by one is the TypeScript reorder's swap with a neighbour of the same owner.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section is unreadable, the effect does not exist or no range owns it, or `to` lies
    /// outside its owner's range; the document is then unchanged.
    pub fn move_effect(&mut self, index: usize, to: usize) -> Result<(), Diagnostic> {
        let tables = self.tables;
        self.edit(|parts| {
            let effects = parts.effect_count();
            if let Some(&past) = [index, to].iter().find(|&&i| i >= effects) {
                return Err(no_record(SectionId::Effects, past, effects));
            }
            let ranges = parts.ranges()?;
            let owner = ranges
                .owner_of(index)
                .ok_or_else(|| partition_error(format!("effect {index} is owned by no range")))?;
            let (start, count) = ranges.range(owner)?;
            if !(start..start + count).contains(&as_i64(to)) {
                return Err(Diagnostic::error(
                    Code::IndexOutOfRange,
                    Some(Path {
                        section: SectionId::Effects,
                        index: Some(to),
                        field: None,
                    }),
                    format!(
                        "effect {to} is outside the effects {start}..{} {owner:?} owns",
                        start + count
                    ),
                ));
            }
            let record: Vec<u8> = parts
                .effects
                .drain(index * tables.effect.size..(index + 1) * tables.effect.size)
                .collect();
            parts
                .effects
                .splice(to * tables.effect.size..to * tables.effect.size, record);
            parts.store(&ranges)
        })
    }

    /// Every finding about the document as it stands: the structural checks decode runs, as errors, and the value
    /// checks the spec declares, as warnings: a closed enum's membership, else a field's domain. No check on the
    /// derived offset and count fields: encode recomputes them.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let tables = self.tables;
        let mut found = match decode(self.tables, &self.bytes) {
            Ok((_, diagnostics)) => diagnostics,
            Err(refused) => return vec![Diagnostic::error(Code::NotFormat, None, refused.to_string())],
        };
        let mut records = vec![(Place::Header, tables.header)];
        if let SectionState::Readable { count, .. } = self.abilities {
            records.extend((0..count).map(|i| (Place::Ability(i), tables.ability)));
        }
        if let SectionState::Readable { count, .. } = self.effects {
            records.extend((0..count).map(|i| (Place::Effect(i), tables.effect)));
        }
        for (place, layout) in records {
            let Ok((base, at)) = self.record(place, "") else {
                continue;
            };
            let path = |field| Path {
                field: Some(field),
                ..at
            };
            record::value_findings(&self.bytes, base, layout, path, &mut found);
        }
        found
    }

    /// The document as compact JSON: every record's fields by name in wire order (a string field as its bytes up to
    /// the first NUL), an unreadable section as `null`, then `diagnostics`.
    #[must_use]
    pub fn to_json(&self, diagnostics: &[Diagnostic]) -> String {
        let tables = self.tables;
        let mut out = String::from("{\"header\":");
        self.push_record(&mut out, Place::Header, tables.header);
        out.push_str(",\"abilities\":");
        self.push_section(&mut out, self.abilities, tables.ability, Place::Ability);
        out.push_str(",\"effects\":");
        self.push_section(&mut out, self.effects, tables.effect, Place::Effect);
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
        let tables = self.tables;
        let mut parts = self.parts()?;
        let result = op(&mut parts)?;
        let bytes = parts.assemble()?;
        let (abilities, effects) = (parts.ability_count(), parts.effect_count());
        self.bytes = bytes;
        self.abilities = SectionState::Readable {
            offset: tables.header.size,
            count: abilities,
        };
        self.effects = SectionState::Readable {
            offset: tables.header.size + abilities * tables.ability.size,
            count: effects,
        };
        Ok(result)
    }

    /// The header, ability and effect records, copied out of the file.
    fn parts(&self) -> Result<Parts, Diagnostic> {
        let tables = self.tables;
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
            tables: self.tables,
            header: slice(0, tables.header.size, SectionId::Header)?,
            abilities: slice(abilities_at, abilities * tables.ability.size, SectionId::Abilities)?,
            effects: slice(effects_at, effects * tables.effect.size, SectionId::Effects)?,
        })
    }

    /// The byte offset of a record and the path naming `field` in it.
    fn record(&self, place: Place, field: &'static str) -> Result<(usize, Path), Diagnostic> {
        let tables = self.tables;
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
            Place::Ability(i) => (SectionId::Abilities, self.abilities, tables.ability, i),
            Place::Effect(i) => (SectionId::Effects, self.effects, tables.effect, i),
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
        let tables = self.tables;
        let record: &Struct = match place {
            Place::Header => tables.header,
            Place::Ability(_) => tables.ability,
            Place::Effect(_) => tables.effect,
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
    tables: &'static Tables,
    header: Vec<u8>,
    abilities: Vec<u8>,
    effects: Vec<u8>,
}

impl Parts {
    fn ability_count(&self) -> usize {
        let tables = self.tables;
        self.abilities.len() / tables.ability.size
    }

    fn effect_count(&self) -> usize {
        let tables = self.tables;
        self.effects.len() / tables.effect.size
    }

    /// The effect ranges as signed numbers, so an edit's arithmetic can be checked before it is stored.
    fn ranges(&self) -> Result<Ranges, Diagnostic> {
        let tables = self.tables;
        let read =
            |record: &[u8], field: &Field, path: Path| uint(record, 0, field).map(as_i64).ok_or_else(|| outside(path));
        let header = section_path(SectionId::Header);
        let equipping = (
            read(&self.header, &tables.header_effects_index, header)?,
            read(&self.header, &tables.header_effects_count, header)?,
        );
        let abilities = self
            .abilities
            .chunks_exact(tables.ability.size)
            .enumerate()
            .map(|(i, record)| {
                let path = Path {
                    section: SectionId::Abilities,
                    index: Some(i),
                    field: None,
                };
                Ok((
                    read(record, &tables.ability_effects_index, path)?,
                    read(record, &tables.ability_effects_count, path)?,
                ))
            })
            .collect::<Result<_, Diagnostic>>()?;
        Ok(Ranges { equipping, abilities })
    }

    /// Inserts one effect record at flat position `at` for `owner`: the owner's count grows by one and every other
    /// range starting at or after `at` moves up by one. Returns the record's index.
    fn insert_effect(
        &mut self,
        ranges: &mut Ranges,
        owner: Owner,
        at: i64,
        record: impl IntoIterator<Item = u8>,
    ) -> Result<usize, Diagnostic> {
        let tables = self.tables;
        let effects = self.effect_count();
        // Past the list, the record lands at its end, as the TypeScript splice puts it.
        let splice = clamp(at, effects) * tables.effect.size;
        self.effects.splice(splice..splice, record);
        ranges.shift(owner, at, 1, effects + 1);
        self.store(ranges)?;
        Ok(clamp(at, effects))
    }

    /// Checks the ranges tile the effect list, then writes them into the header and ability records.
    fn store(&mut self, ranges: &Ranges) -> Result<(), Diagnostic> {
        let tables = self.tables;
        ranges.check(self.effect_count())?;
        put(&mut self.header, &tables.header_effects_index, ranges.equipping.0)?;
        put(&mut self.header, &tables.header_effects_count, ranges.equipping.1)?;
        for (record, &(start, count)) in self
            .abilities
            .chunks_exact_mut(tables.ability.size)
            .zip(&ranges.abilities)
        {
            put(record, &tables.ability_effects_index, start)?;
            put(record, &tables.ability_effects_count, count)?;
        }
        Ok(())
    }

    /// The file: header, abilities, effects, with the abilities offset and count and the effects offset recomputed.
    fn assemble(&self) -> Result<Vec<u8>, Diagnostic> {
        let tables = self.tables;
        let mut bytes = [self.header.as_slice(), &self.abilities, &self.effects].concat();
        put(&mut bytes, &tables.abilities_offset, as_i64(tables.header.size))?;
        put(&mut bytes, &tables.abilities_count, as_i64(self.ability_count()))?;
        put(
            &mut bytes,
            &tables.effects_offset,
            as_i64(tables.header.size + self.abilities.len()),
        )?;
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

    /// The range `owner` stores.
    fn range(&self, owner: Owner) -> Result<(i64, i64), Diagnostic> {
        match owner {
            Owner::Equipping => Ok(self.equipping),
            Owner::Ability(i) => self
                .abilities
                .get(i)
                .copied()
                .ok_or_else(|| no_record(SectionId::Abilities, i, self.abilities.len())),
        }
    }

    /// Re-derives every range as a running offset: the equipping range at 0, then each ability's after the one
    /// before it. An ability operation moves whole runs of effects, so the counts alone fix the layout.
    fn relink(&mut self) {
        self.equipping.0 = 0;
        let mut running = self.equipping.1;
        for ability in &mut self.abilities {
            ability.0 = running;
            running += ability.1;
        }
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

/// A signed range bound held to `0..=len`, as a JavaScript `slice` holds its arguments.
fn clamp(at: i64, len: usize) -> usize {
    usize::try_from(at.max(0)).map_or(len, |at| at.min(len))
}

/// The records `start..start + count` of a list of `len`, as a JavaScript `slice` takes them: each bound held to the
/// list, and an end before the start an empty run.
fn span((start, count): (i64, i64), len: usize) -> Range<usize> {
    let from = clamp(start, len);
    from..clamp(start + count, len).max(from)
}

fn no_position(section: SectionId, at: usize, count: usize) -> Diagnostic {
    Diagnostic::error(
        Code::IndexOutOfRange,
        Some(section_path(section)),
        format!("{section:?} has {count} records, no position {at} to insert at"),
    )
}
