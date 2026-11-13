//! Exact input bytes for the journal, with canonical records for structural edits.
use std::collections::BTreeMap;

use super::*;
use crate::ie_common::{SectionInfo, SectionState};
use crate::store::{Failure, Layout, Op, SectionLayout};
use crate::table::Int;

/// The seven host sections. The effect size in a document's layout follows its version byte.
#[must_use]
pub fn sections() -> [SectionInfo; 7] {
    [
        SectionInfo {
            id: SectionId::Header,
            record_size: HEADER.size,
        },
        SectionInfo {
            id: SectionId::KnownSpells,
            record_size: KNOWN_SPELL.size,
        },
        SectionInfo {
            id: SectionId::SpellMemInfo,
            record_size: SPELL_MEM_INFO.size,
        },
        SectionInfo {
            id: SectionId::MemorizedSpells,
            record_size: MEMORIZED_SPELL.size,
        },
        SectionInfo {
            id: SectionId::Effects,
            record_size: EFFECT_V1.size,
        },
        SectionInfo {
            id: SectionId::Items,
            record_size: ITEM.size,
        },
        SectionInfo {
            id: SectionId::ItemSlots,
            record_size: 2,
        },
    ]
}

fn bad(message: &str) -> Diagnostic {
    Diagnostic::error(Code::WrongKind, None, message.into())
}

fn place(section: u32, index: usize) -> Result<Place, Diagnostic> {
    if section == 0 && index == 0 {
        return Ok(Place::Header);
    }
    SECTIONS
        .get(section.wrapping_sub(1) as usize)
        .copied()
        .map(|s| Place::Record(s, index))
        .ok_or_else(|| bad("unknown CRE section or header record"))
}

/// A creature retaining its complete source for byte-exact undo, including unreadable sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDoc {
    bytes: Vec<u8>,
    doc: Doc,
}

impl BoundaryDoc {
    /// Opens a creature and reports structural and value findings.
    /// # Errors
    /// Refuses an incomplete or unsupported header.
    pub fn decode(bytes: &[u8]) -> Result<(Self, Vec<Diagnostic>), Refused> {
        let (doc, _) = decode(bytes)?;
        let result = Self {
            bytes: bytes.to_vec(),
            doc,
        };
        let findings = result.validate();
        Ok((result, findings))
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub(crate) fn structure_editable(&self) -> bool {
        self.doc.structure_editable()
    }
    pub(crate) fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        self.doc.encode()
    }
    pub(crate) fn validate(&self) -> Vec<Diagnostic> {
        let mut findings = self.doc.validate();
        if let Err(finding) = self.doc.check_memorization() {
            findings.push(finding);
        }
        findings
    }

    pub(crate) fn layout(&self) -> Layout {
        let mut info = sections();
        info[4].record_size = super::layout(Section::Effects, self.doc.effect_version).size;
        let mut sections = vec![SectionLayout {
            info: info[0],
            state: SectionState::Readable { offset: 0, count: 1 },
        }];
        for section in SECTIONS {
            let state = match &self.doc.sections[section.index()] {
                Records::Readable { stored_offset, records } => SectionState::Readable {
                    offset: *stored_offset,
                    count: records.len(),
                },
                Records::Unreadable => SectionState::Unreadable,
            };
            sections.push(SectionLayout {
                info: info[section.index() + 1],
                state,
            });
        }
        sections.push(SectionLayout {
            info: info[6],
            state: if self.doc.slots.is_some() {
                SectionState::Readable {
                    offset: uint(&self.doc.header, 0, &ITEM_SLOTS_OFFSET).unwrap_or(0),
                    count: ITEM_SLOT_COUNT,
                }
            } else {
                SectionState::Unreadable
            },
        });
        Layout {
            sections,
            effect_ranges: Vec::new(),
            structure_editable: self.structure_editable(),
        }
    }

    pub(crate) fn get(&self, section: u32, index: usize, name: &str) -> Result<Value, Diagnostic> {
        if section == 6 {
            if name != "value" {
                return Err(bad("item slots have one value field"));
            }
            return self.doc.slot(index).map(Value::Int);
        }
        self.doc.get(place(section, index)?, name)
    }

    pub(crate) fn set(&mut self, section: u32, index: usize, name: &str, value: &Value) -> Result<(), Diagnostic> {
        let state = self
            .layout()
            .sections
            .get(section as usize)
            .map(|s| s.state)
            .ok_or_else(|| bad("unknown CRE section"))?;
        let SectionState::Readable { offset, .. } = state else {
            return Err(bad("unreadable CRE section"));
        };
        if section == 6 {
            let Value::Int(value) = value else {
                return Err(bad("item slot needs an integer"));
            };
            if name != "value" {
                return Err(bad("item slots have one value field"));
            }
            self.doc.set_slot(index, *value)?;
            Int::I16
                .write(&mut self.bytes, offset + index * 2, *value)
                .ok_or_else(|| outside(section_path(SectionId::ItemSlots)))?;
        } else {
            let place = place(section, index)?;
            let (_, field, path) = self.doc.locate(place, name)?;
            if section == 0 && name == EFFECT_VERSION.name {
                return Err(Diagnostic::error(
                    Code::ReadOnly,
                    Some(path),
                    "effect version determines the record layout".into(),
                ));
            }
            let size = if section == 0 {
                HEADER.size
            } else {
                super::layout(SECTIONS[section as usize - 1], self.doc.effect_version).size
            };
            if section == 2
                && name == tables::MEM_COUNT
                && let Value::Int(requested) = value
                && self
                    .doc
                    .normalized_count(index)
                    .is_some_and(|count| *requested == as_i64(count))
            {
                record::restore(&mut self.bytes, offset + index * size, field, value, path)?;
            } else {
                record::write(&mut self.bytes, offset + index * size, field, value, path)?;
            }
        }
        // A field may alias another readable section in a damaged file. Rebuild the record view from the bytes.
        self.doc = decode(&self.bytes).map_err(|e| bad(&e.to_string()))?.0;
        Ok(())
    }

    pub(crate) fn apply(&mut self, op: &Op) -> Result<Option<usize>, Failure> {
        let result = self.doc.apply(op).map_err(|d| Failure::Refused(vec![d]))?;
        self.bytes = self.doc.encode().map_err(|d| Failure::Refused(vec![d]))?;
        self.doc = decode(&self.bytes).map_err(|e| Failure::BadInput(e.to_string()))?.0;
        Ok(result)
    }
}

/// Creates a canonical creature from seven section maps, or defaults when no maps are supplied.
/// # Errors
/// Refuses unknown fields, invalid record shapes and values outside their wire codecs.
pub fn create(rows: &[Vec<BTreeMap<String, Value>>]) -> Result<Vec<u8>, Diagnostic> {
    if !rows.is_empty() && (rows.len() != 7 || rows[0].len() != 1 || rows[6].len() != ITEM_SLOT_COUNT) {
        return Err(bad("CRE needs one header, five record lists and forty item slots"));
    }
    let mut header = vec![0; HEADER.size];
    header[..4].copy_from_slice(SIGNATURE);
    header[4..8].copy_from_slice(VERSION);
    if let Some(records) = rows.first() {
        restore(&mut header, &HEADER, SectionId::Header, &records[0])?;
    }
    let version = match uint(&header, 0, &EFFECT_VERSION) {
        Some(0) => EffectVersion::V1,
        Some(1) => EffectVersion::V2,
        _ => return Err(bad("effect version must be 0 or 1")),
    };
    let mut doc = Doc {
        header,
        effect_version: version,
        sections: std::array::from_fn(|_| Records::Readable {
            stored_offset: 0,
            records: Vec::new(),
        }),
        slots: Some(vec![0xff; ITEM_SLOTS_SIZE]),
        findings: Vec::new(),
    };
    for section in SECTIONS {
        let (offset, _) = section.fields();
        let stored_offset = uint(&doc.header, 0, offset).unwrap_or(0);
        let table = super::layout(section, version);
        let mut records = Vec::new();
        if !rows.is_empty() {
            for row in &rows[section.index() + 1] {
                let mut bytes = vec![0; table.size];
                restore(&mut bytes, table, section.id(), row)?;
                records.push(bytes);
            }
        }
        doc.sections[section.index()] = Records::Readable { stored_offset, records };
    }
    if !rows.is_empty() {
        for (index, row) in rows[6].iter().enumerate() {
            if row.len() != 1 {
                return Err(bad("item slot needs one value"));
            }
            let Some(Value::Int(value)) = row.get("value") else {
                return Err(bad("item slot needs an integer"));
            };
            doc.write_slot(index, *value)?;
        }
    }
    let bytes = doc.encode()?;
    decode(&bytes).map_err(|error| bad(&error.to_string()))?;
    Ok(bytes)
}

fn restore(
    bytes: &mut [u8],
    table: &Struct,
    section: SectionId,
    values: &BTreeMap<String, Value>,
) -> Result<(), Diagnostic> {
    for (name, value) in values {
        let field = table
            .field(name)
            .ok_or_else(|| bad(&format!("unknown CRE field {name}")))?;
        record::restore(
            bytes,
            0,
            field,
            value,
            Path {
                field: Some(field.name),
                ..section_path(section)
            },
        )?;
    }
    Ok(())
}
