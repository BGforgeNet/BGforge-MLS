//! CRE v1.0: a tolerant decoder, field access by name, the item operations a mod needs, and an encoder writing the
//! canonical layout.
//!
//! Layout, as the TypeScript parser reads it: a fixed header; five counted sections at offsets the header stores
//! (known spells, spell-memorization records, memorized spells, effects, items), the effect record being version 1
//! or 2 by a header byte; and a fixed block of 16-bit item slots. The encoder writes the sections in that order
//! after the header, then the slot block, as the TypeScript writer does.

use std::fmt;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::record::{self, as_i64, no_record, outside, put, section_path, uint};
use crate::table::{Field, Struct};

pub use crate::record::Value;

mod tables {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/cre_tables.rs"));
}

use tables::{
    EFFECT_V1, EFFECT_V2, EFFECT_VERSION, EFFECTS_COUNT, EFFECTS_OFFSET, HEADER, ITEM, ITEM_REF_SLOT_COUNT,
    ITEM_SLOT_COUNT, ITEM_SLOT_LABELS, ITEM_SLOTS_OFFSET, ITEMS_COUNT, ITEMS_OFFSET, KNOWN_SPELL, KNOWN_SPELLS_COUNT,
    KNOWN_SPELLS_OFFSET, MEMORIZED_SPELL, MEMORIZED_SPELLS_COUNT, MEMORIZED_SPELLS_OFFSET, SIGNATURE, SIGNATURE_FIELD,
    SPELL_MEM_INFO, SPELL_MEM_INFO_COUNT, SPELL_MEM_INFO_OFFSET, VERSION, VERSION_FIELD,
};

/// Strictness policy, the one ITM applies: a section whose count is zero is never read, so its stored offset is not
/// checked. `ohhghst1` to `ohhghst3` store such an offset past the end of the file, and WeiDU patches them.
const IGNORE_OFFSET_OF_EMPTY_SECTION: bool = true;

/// The hash of the spec export these tables were generated from.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// Bytes of the item-slot block.
const ITEM_SLOTS_SIZE: usize = ITEM_SLOT_COUNT * 2;

/// The slot holding the selected weapon (0 to 3 for Weapon 1 to 4), after the item-index slots and the magic slot.
pub const SELECTED_WEAPON_SLOT: usize = ITEM_SLOT_COUNT - 2;

/// An empty slot.
const EMPTY: i64 = -1;

/// The slot's label in the spec's slot table ("Weapon 1", "Inventory 3"), or `None` past the block.
#[must_use]
pub fn slot_label(slot: usize) -> Option<&'static str> {
    ITEM_SLOT_LABELS.get(slot).copied()
}

/// Why decode refused the bytes: they are not a CRE v1.0 file this decoder reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Fewer bytes than the header.
    TooShort {
        /// Bytes given.
        len: usize,
        /// Header size.
        need: usize,
    },
    /// The first four bytes are not the CRE signature.
    Signature {
        /// The bytes found.
        found: Vec<u8>,
    },
    /// The version is not V1.0.
    Version {
        /// The bytes found.
        found: Vec<u8>,
    },
    /// The effect-version byte is neither 0 (version 1 effects) nor 1 (version 2).
    EffectVersion {
        /// The value found.
        found: i64,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, need } => write!(f, "{len} bytes, the CRE header needs {need}"),
            Self::Signature { found } => {
                write!(f, "signature {:?}, expected \"CRE \"", found.escape_ascii().to_string())
            }
            Self::Version { found } => write!(f, "version {:?}, expected \"V1.0\"", found.escape_ascii().to_string()),
            Self::EffectVersion { found } => write!(f, "effect version {found}, expected 0 or 1"),
        }
    }
}

impl std::error::Error for Refused {}

/// A counted section of a creature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// Known spells.
    KnownSpells,
    /// Spell-memorization records.
    SpellMemInfo,
    /// Memorized spells.
    MemorizedSpells,
    /// Effects, version 1 or 2.
    Effects,
    /// The item table.
    Items,
}

/// The sections in the canonical layout's order.
const SECTIONS: [Section; 5] = [
    Section::KnownSpells,
    Section::SpellMemInfo,
    Section::MemorizedSpells,
    Section::Effects,
    Section::Items,
];

impl Section {
    const fn index(self) -> usize {
        match self {
            Self::KnownSpells => 0,
            Self::SpellMemInfo => 1,
            Self::MemorizedSpells => 2,
            Self::Effects => 3,
            Self::Items => 4,
        }
    }

    const fn id(self) -> SectionId {
        match self {
            Self::KnownSpells => SectionId::KnownSpells,
            Self::SpellMemInfo => SectionId::SpellMemInfo,
            Self::MemorizedSpells => SectionId::MemorizedSpells,
            Self::Effects => SectionId::Effects,
            Self::Items => SectionId::Items,
        }
    }

    const fn fields(self) -> (&'static Field, &'static Field) {
        match self {
            Self::KnownSpells => (&KNOWN_SPELLS_OFFSET, &KNOWN_SPELLS_COUNT),
            Self::SpellMemInfo => (&SPELL_MEM_INFO_OFFSET, &SPELL_MEM_INFO_COUNT),
            Self::MemorizedSpells => (&MEMORIZED_SPELLS_OFFSET, &MEMORIZED_SPELLS_COUNT),
            Self::Effects => (&EFFECTS_OFFSET, &EFFECTS_COUNT),
            Self::Items => (&ITEMS_OFFSET, &ITEMS_COUNT),
        }
    }
}

/// Which effect record the creature carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectVersion {
    /// The 0x30-byte record ITM and SPL use.
    V1,
    /// The 0x108-byte EFF body.
    V2,
}

/// A record of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The header.
    Header,
    /// Record `n` of a section.
    Record(Section, usize),
}

/// A section's records, or that they lie outside the file.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Records {
    Readable {
        stored_offset: usize,
        records: Vec<Vec<u8>>,
    },
    Unreadable,
}

/// A decoded creature: the header, each section's records, and the item-slot block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    header: Vec<u8>,
    effect_version: EffectVersion,
    sections: [Records; 5],
    slots: Option<Vec<u8>>,
}

fn layout(section: Section, version: EffectVersion) -> &'static Struct {
    match (section, version) {
        (Section::KnownSpells, _) => &KNOWN_SPELL,
        (Section::SpellMemInfo, _) => &SPELL_MEM_INFO,
        (Section::MemorizedSpells, _) => &MEMORIZED_SPELL,
        (Section::Effects, EffectVersion::V1) => &EFFECT_V1,
        (Section::Effects, EffectVersion::V2) => &EFFECT_V2,
        (Section::Items, _) => &ITEM,
    }
}

/// Decodes a CRE v1.0 file. Refuses only bytes that are not one (signature, version, an effect version other than
/// 0 or 1, shorter than the header); a section or the slot block outside the file becomes a diagnostic and is
/// marked unreadable.
///
/// # Errors
///
/// [`Refused`] when the bytes are not a CRE v1.0 file.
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
    let effect_version = match header(&EFFECT_VERSION)? {
        0 => EffectVersion::V1,
        1 => EffectVersion::V2,
        other => return Err(Refused::EffectVersion { found: as_i64(other) }),
    };

    let mut diagnostics = Vec::new();
    let mut sections: [Records; 5] = std::array::from_fn(|_| Records::Unreadable);
    for section in SECTIONS {
        let (offset_field, count_field) = section.fields();
        let (offset, count) = (header(offset_field)?, header(count_field)?);
        let size = layout(section, effect_version).size;
        let end = count.checked_mul(size).and_then(|len| len.checked_add(offset));
        sections[section.index()] = match end {
            _ if count == 0 && IGNORE_OFFSET_OF_EMPTY_SECTION => Records::Readable {
                stored_offset: offset,
                records: Vec::new(),
            },
            Some(end) if end <= bytes.len() => Records::Readable {
                stored_offset: offset,
                records: bytes[offset..end].chunks(size).map(<[u8]>::to_vec).collect(),
            },
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::SectionOutsideFile,
                    Some(section_path(section.id())),
                    format!(
                        "{count} {section:?} records of {size:#x} bytes at {offset:#x} extend past the end of the file ({:#x})",
                        bytes.len()
                    ),
                ));
                Records::Unreadable
            }
        };
    }
    let slots_at = header(&ITEM_SLOTS_OFFSET)?;
    let slots = match slots_at.checked_add(ITEM_SLOTS_SIZE) {
        Some(end) if end <= bytes.len() => Some(bytes[slots_at..end].to_vec()),
        _ => {
            diagnostics.push(Diagnostic::error(
                Code::SectionOutsideFile,
                Some(section_path(SectionId::ItemSlots)),
                format!(
                    "the item-slot block of {ITEM_SLOTS_SIZE:#x} bytes at {slots_at:#x} extends past the end of the file ({:#x})",
                    bytes.len()
                ),
            ));
            None
        }
    };
    Ok((
        Doc {
            header: bytes[..HEADER.size].to_vec(),
            effect_version,
            sections,
            slots,
        },
        diagnostics,
    ))
}

impl Doc {
    /// The effect record version.
    #[must_use]
    pub const fn effect_version(&self) -> EffectVersion {
        self.effect_version
    }

    /// How many records a section holds, or `None` when it could not be read.
    #[must_use]
    pub fn count(&self, section: Section) -> Option<usize> {
        match &self.sections[section.index()] {
            Records::Readable { records, .. } => Some(records.len()),
            Records::Unreadable => None,
        }
    }

    /// Whether every section and the slot block were readable, which structure operations and encode need.
    #[must_use]
    pub fn structure_editable(&self) -> bool {
        self.slots.is_some() && self.sections.iter().all(|s| matches!(s, Records::Readable { .. }))
    }

    /// Reads a field of a record.
    ///
    /// # Errors
    ///
    /// A diagnostic when the record or the field does not exist, or the record's section is unreadable.
    pub fn get(&self, place: Place, name: &str) -> Result<Value, Diagnostic> {
        let (bytes, field, path) = self.locate(place, name)?;
        record::read(bytes, 0, field).ok_or_else(|| outside(path))
    }

    /// Writes a field of a record, after checking it may be set and the value fits; a refused value changes nothing.
    ///
    /// # Errors
    ///
    /// A diagnostic when the field cannot be addressed, is structure or identity, or the value does not fit it.
    pub fn set(&mut self, place: Place, name: &str, value: &Value) -> Result<(), Diagnostic> {
        let (field, path) = {
            let (_, field, path) = self.locate(place, name)?;
            (field, path)
        };
        let bytes = self.record_mut(place)?;
        record::write(bytes, 0, field, value, path)
    }

    /// The value of an item slot: an index into the item table, -1 for an empty slot, or for the last two slots the
    /// selected weapon and its ability.
    ///
    /// # Errors
    ///
    /// A diagnostic when the slot block is unreadable or `slot` is past it.
    pub fn slot(&self, slot: usize) -> Result<i64, Diagnostic> {
        let slots = self.slots()?;
        crate::table::Int::I16
            .read(slots, slot * 2)
            .ok_or_else(|| no_record(SectionId::ItemSlots, slot, ITEM_SLOT_COUNT))
    }

    /// Sets an item slot; an item-index slot takes -1 or an index into the item table.
    ///
    /// # Errors
    ///
    /// A diagnostic when the slot block is unreadable, `slot` is past it, or the value does not fit the slot.
    pub fn set_slot(&mut self, slot: usize, value: i64) -> Result<(), Diagnostic> {
        if slot < ITEM_REF_SLOT_COUNT {
            let items = self.items()?.len();
            if value != EMPTY && usize::try_from(value).map_or(true, |v| v >= items) {
                return Err(Diagnostic::error(
                    Code::IndexOutOfRange,
                    Some(Path {
                        section: SectionId::ItemSlots,
                        index: Some(slot),
                        field: None,
                    }),
                    format!("slot {slot} = {value} names no item of the {items} in the table"),
                ));
            }
        }
        self.write_slot(slot, value)
    }

    /// Removes item `index` and relinks the item-index slots: a slot holding it empties, a slot holding a later
    /// item follows it down. The selected-weapon slots are left as they are.
    ///
    /// # Errors
    ///
    /// A diagnostic when the structure is unreadable or the item does not exist.
    pub fn remove_item(&mut self, index: usize) -> Result<(), Diagnostic> {
        self.require_editable()?;
        let count = self.items()?.len();
        if index >= count {
            return Err(no_record(SectionId::Items, index, count));
        }
        self.items_mut()?.remove(index);
        let removed = as_i64(index);
        for slot in 0..ITEM_REF_SLOT_COUNT {
            let value = self.slot(slot)?;
            if value == removed {
                self.write_slot(slot, EMPTY)?;
            } else if value > removed {
                self.write_slot(slot, value - 1)?;
            }
        }
        Ok(())
    }

    /// Adds an item as WeiDU's `ADD_CRE_ITEM` does on a BG2-style game: into the first of `slots` that is empty, or,
    /// when none is, into the first after moving its item to the first empty inventory slot; with `equip` into a
    /// weapon slot it becomes the selected weapon, and a `two_handed` one moves the shield to the inventory first.
    /// Returns the new item's index.
    ///
    /// # Errors
    ///
    /// A diagnostic when the structure is unreadable, `slots` is empty, or the item record cannot hold a value.
    pub fn add_item(
        &mut self,
        item: &NewItem<'_>,
        slots: &[usize],
        equip: bool,
        two_handed: bool,
    ) -> Result<usize, Diagnostic> {
        self.require_editable()?;
        let first = *slots.first().ok_or_else(|| {
            Diagnostic::error(
                Code::IndexOutOfRange,
                Some(section_path(SectionId::ItemSlots)),
                "no slot to add the item to".to_owned(),
            )
        })?;
        let target = match slots.iter().copied().find(|&s| self.slot(s) == Ok(EMPTY)) {
            Some(empty) => empty,
            None => {
                self.move_to_inventory(first)?;
                first
            }
        };
        self.equip_into(target, equip, two_handed)?;
        let record = item.record()?;
        let items = self.items_mut()?;
        items.push(record);
        let index = items.len() - 1;
        self.write_slot(target, as_i64(index))?;
        Ok(index)
    }

    /// Replaces the item in the first of `slots` that holds one, as WeiDU's `REPLACE_CRE_ITEM` does: the record
    /// takes the new resref, charges and flags and keeps only that slot; with no such slot it adds the item instead
    /// ([`Self::add_item`]). Returns the item's index.
    ///
    /// # Errors
    ///
    /// As [`Self::add_item`].
    pub fn replace_item(
        &mut self,
        item: &NewItem<'_>,
        slots: &[usize],
        equip: bool,
        two_handed: bool,
    ) -> Result<usize, Diagnostic> {
        self.require_editable()?;
        let Some(target) = slots.iter().copied().find(|&s| self.slot(s).is_ok_and(|v| v != EMPTY)) else {
            return self.add_item(item, slots, equip, two_handed);
        };
        self.equip_into(target, equip, two_handed)?;
        let index = usize::try_from(self.slot(target)?).map_err(|_| outside(section_path(SectionId::ItemSlots)))?;
        let record = item.record()?;
        *self
            .items_mut()?
            .get_mut(index)
            .ok_or_else(|| no_record(SectionId::Items, index, 0))? = record;
        // The replaced record keeps only `target`, as WeiDU's item model rebuilds its slot list.
        for slot in 0..ITEM_REF_SLOT_COUNT {
            if slot != target && self.slot(slot)? == as_i64(index) {
                self.write_slot(slot, EMPTY)?;
            }
        }
        Ok(index)
    }

    /// Encodes the document in the canonical layout: header, the five sections in order, the item-slot block, with
    /// each section's count and offset recomputed. An empty section keeps its stored offset unless that lies past
    /// the new end of the file, as the TypeScript writer leaves it.
    ///
    /// # Errors
    ///
    /// A diagnostic when a section or the slot block is unreadable, or a count or offset does not fit its field.
    pub fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        self.require_editable()?;
        let mut header = self.header.clone();
        record::mask_packed(&mut header, &HEADER);
        let mut at = HEADER.size;
        let mut placed = Vec::with_capacity(SECTIONS.len());
        for section in SECTIONS {
            let records = self.records(section)?;
            placed.push((section, at, records));
            at += records.iter().map(Vec::len).sum::<usize>();
        }
        let slots_at = at;
        let total = slots_at + ITEM_SLOTS_SIZE;
        for (section, computed, records) in &placed {
            let (offset_field, count_field) = section.fields();
            put(&mut header, count_field, as_i64(records.len()))?;
            let offset = match &self.sections[section.index()] {
                Records::Readable { stored_offset, .. } if records.is_empty() && *stored_offset <= total => {
                    *stored_offset
                }
                Records::Readable { .. } | Records::Unreadable => *computed,
            };
            put(&mut header, offset_field, as_i64(offset))?;
        }
        put(&mut header, &ITEM_SLOTS_OFFSET, as_i64(slots_at))?;
        let mut out = header;
        for (_, _, records) in placed {
            for record in records {
                out.extend_from_slice(record);
            }
        }
        out.extend_from_slice(self.slots()?);
        Ok(out)
    }

    /// The decode findings of the encoded document plus the spec's value checks over every record, as warnings.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let bytes = match self.encode() {
            Ok(bytes) => bytes,
            Err(_) => return self.structural_findings(),
        };
        let mut found = match decode(&bytes) {
            Ok((_, diagnostics)) => diagnostics,
            Err(refused) => return vec![Diagnostic::error(Code::NotFormat, None, refused.to_string())],
        };
        let header_path = |field| Path {
            section: SectionId::Header,
            index: None,
            field: Some(field),
        };
        record::value_findings(&self.header, 0, &HEADER, header_path, &mut found);
        for section in SECTIONS {
            let Ok(records) = self.records(section) else { continue };
            let table = layout(section, self.effect_version);
            for (i, bytes) in records.iter().enumerate() {
                let path = |field| Path {
                    section: section.id(),
                    index: Some(i),
                    field: Some(field),
                };
                record::value_findings(bytes, 0, table, path, &mut found);
            }
        }
        found
    }

    /// Decode's own findings for a document whose structure could not be encoded.
    fn structural_findings(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for section in SECTIONS {
            if matches!(self.sections[section.index()], Records::Unreadable) {
                found.push(Diagnostic::error(
                    Code::SectionUnreadable,
                    Some(section_path(section.id())),
                    format!("{section:?} lies outside the file"),
                ));
            }
        }
        if self.slots.is_none() {
            found.push(Diagnostic::error(
                Code::SectionUnreadable,
                Some(section_path(SectionId::ItemSlots)),
                "the item-slot block lies outside the file".to_owned(),
            ));
        }
        found
    }

    fn require_editable(&self) -> Result<(), Diagnostic> {
        if self.structure_editable() {
            Ok(())
        } else {
            Err(Diagnostic::error(
                Code::SectionUnreadable,
                None,
                "a section or the item-slot block could not be read, so the structure cannot change".to_owned(),
            ))
        }
    }

    fn records(&self, section: Section) -> Result<&Vec<Vec<u8>>, Diagnostic> {
        match &self.sections[section.index()] {
            Records::Readable { records, .. } => Ok(records),
            Records::Unreadable => Err(unreadable(section.id())),
        }
    }

    fn items(&self) -> Result<&Vec<Vec<u8>>, Diagnostic> {
        self.records(Section::Items)
    }

    fn items_mut(&mut self) -> Result<&mut Vec<Vec<u8>>, Diagnostic> {
        match &mut self.sections[Section::Items.index()] {
            Records::Readable { records, .. } => Ok(records),
            Records::Unreadable => Err(unreadable(SectionId::Items)),
        }
    }

    fn slots(&self) -> Result<&[u8], Diagnostic> {
        self.slots.as_deref().ok_or_else(|| unreadable(SectionId::ItemSlots))
    }

    fn write_slot(&mut self, slot: usize, value: i64) -> Result<(), Diagnostic> {
        let slots = self.slots.as_mut().ok_or_else(|| unreadable(SectionId::ItemSlots))?;
        record::check_range(crate::table::Int::I16, value).map_err(|message| {
            Diagnostic::error(Code::OutOfRange, Some(section_path(SectionId::ItemSlots)), message)
        })?;
        crate::table::Int::I16
            .write(slots, slot * 2, value)
            .ok_or_else(|| no_record(SectionId::ItemSlots, slot, ITEM_SLOT_COUNT))
    }

    /// Moves the item in `slot` to the first empty inventory slot (21 to 36, as WeiDU's BG2-style list), or to the
    /// last one when every inventory slot is taken, as WeiDU falls back.
    fn move_to_inventory(&mut self, slot: usize) -> Result<(), Diagnostic> {
        let occupant = self.slot(slot)?;
        if occupant == EMPTY {
            return Ok(());
        }
        const INVENTORY: std::ops::RangeInclusive<usize> = 21..=36;
        let free = INVENTORY
            .clone()
            .find(|&s| self.slot(s) == Ok(EMPTY))
            .unwrap_or(*INVENTORY.end());
        self.write_slot(free, occupant)?;
        self.write_slot(slot, EMPTY)
    }

    /// The selected-weapon effect of equipping into `target`: a weapon slot (Weapon 1 to 4) becomes the selected
    /// weapon, after the shield moves to the inventory for a two-handed weapon.
    fn equip_into(&mut self, target: usize, equip: bool, two_handed: bool) -> Result<(), Diagnostic> {
        const WEAPON_SLOTS: std::ops::RangeInclusive<usize> = 9..=12;
        const SHIELD_SLOT: usize = 2;
        if equip && WEAPON_SLOTS.contains(&target) {
            if two_handed {
                self.move_to_inventory(SHIELD_SLOT)?;
            }
            self.write_slot(SELECTED_WEAPON_SLOT, as_i64(target - WEAPON_SLOTS.start()))?;
        }
        Ok(())
    }

    fn record_mut(&mut self, place: Place) -> Result<&mut Vec<u8>, Diagnostic> {
        match place {
            Place::Header => Ok(&mut self.header),
            Place::Record(section, i) => match &mut self.sections[section.index()] {
                Records::Readable { records, .. } => {
                    let count = records.len();
                    records.get_mut(i).ok_or_else(|| no_record(section.id(), i, count))
                }
                Records::Unreadable => Err(unreadable(section.id())),
            },
        }
    }

    fn locate(&self, place: Place, name: &str) -> Result<(&[u8], &'static Field, Path), Diagnostic> {
        let (bytes, table, path): (&[u8], &'static Struct, Path) = match place {
            Place::Header => (&self.header, &HEADER, section_path(SectionId::Header)),
            Place::Record(section, i) => {
                let records = self.records(section)?;
                let bytes = records
                    .get(i)
                    .ok_or_else(|| no_record(section.id(), i, records.len()))?;
                let path = Path {
                    section: section.id(),
                    index: Some(i),
                    field: None,
                };
                (bytes, layout(section, self.effect_version), path)
            }
        };
        let field = table.field(name).ok_or_else(|| {
            Diagnostic::error(
                Code::UnknownField,
                None,
                format!("the {} record has no field {name:?}", table.name),
            )
        })?;
        Ok((
            bytes,
            field,
            Path {
                field: Some(field.name),
                ..path
            },
        ))
    }
}

/// An item record to add or put in place of another: resref, charges and flags, the expiration time zero, as
/// WeiDU writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewItem<'a> {
    /// The item's resref, upper-cased as WeiDU writes it.
    pub resref: &'a [u8],
    /// The three charge counts.
    pub charges: [i64; 3],
    /// The item flags (identified, unstealable, stolen, undroppable).
    pub flags: i64,
}

impl NewItem<'_> {
    fn record(&self) -> Result<Vec<u8>, Diagnostic> {
        let mut bytes = vec![0; ITEM.size];
        let upper = self.resref.to_ascii_uppercase();
        let path = section_path(SectionId::Items);
        let field = |name: &str| {
            ITEM.field(name).ok_or_else(|| {
                Diagnostic::error(Code::UnknownField, None, format!("the item record has no field {name}"))
            })
        };
        record::write(&mut bytes, 0, field("item")?, &Value::Chars(upper), path)?;
        for (name, charge) in ["quantity1", "quantity2", "quantity3"].into_iter().zip(self.charges) {
            put(&mut bytes, field(name)?, charge)?;
        }
        put(&mut bytes, field("itemFlags")?, self.flags)?;
        Ok(bytes)
    }
}

fn unreadable(section: SectionId) -> Diagnostic {
    Diagnostic::error(
        Code::SectionUnreadable,
        Some(section_path(section)),
        format!("{section:?} could not be read"),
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
