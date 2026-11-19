//! A fixed header followed by one v2 effect, using the shared effect field tables.
use std::collections::BTreeMap;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::ie_common::{Refused, SectionInfo, SectionState, effects};
use crate::record::{self, Value, no_record, outside, section_path};
use crate::table::{Field, Struct};

mod tables {
    use crate::table::{Field, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/eff_tables.rs"));
}

/// Hash of the generated wire specification.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// The EFF v2 file header's wire layout.
#[must_use]
pub fn header_layout() -> &'static Struct {
    &tables::HEADER
}

/// The v2 effect body's wire layout. Field offsets start after the EFF file header.
#[must_use]
pub fn effect_layout() -> &'static Struct {
    &effects::V2
}

/// Header and the single v2 effect in host order.
#[must_use]
pub fn sections() -> [SectionInfo; 2] {
    [
        SectionInfo {
            id: SectionId::Header,
            record_size: tables::HEADER.size,
        },
        SectionInfo {
            id: SectionId::Effects,
            record_size: effects::V2.size,
        },
    ]
}

/// The bytes as read or edited. A truncated body is retained but cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    bytes: Vec<u8>,
}

/// Reads an EFF v2, retaining a truncated effect with a diagnostic.
/// # Errors
/// Refuses an incomplete header or a different signature or version.
pub fn decode(bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    if bytes.len() < tables::HEADER.size {
        return Err(Refused::TooShort {
            format: "EFF",
            len: bytes.len(),
            need: tables::HEADER.size,
        });
    }
    if &bytes[..4] != tables::SIGNATURE {
        return Err(Refused::Signature {
            expected: tables::SIGNATURE,
            found: bytes[..4].to_vec(),
        });
    }
    if &bytes[4..8] != tables::VERSION {
        return Err(Refused::Version {
            expected: tables::VERSION,
            found: bytes[4..8].to_vec(),
        });
    }
    let doc = Doc { bytes: bytes.to_vec() };
    let findings = doc.validate();
    Ok((doc, findings))
}

/// Builds a fixed effect from field maps, or creates the default record from an empty list.
/// # Errors
/// Refuses invalid section shapes, unknown fields, values that do not fit or a different identity.
pub fn create(rows: &[Vec<BTreeMap<String, Value>>]) -> Result<Vec<u8>, Diagnostic> {
    if !rows.is_empty() && (rows.len() != 2 || rows.iter().any(|r| r.len() != 1)) {
        return Err(Diagnostic::error(
            Code::WrongKind,
            None,
            "EFF needs one header and one effect".into(),
        ));
    }
    let mut doc = Doc {
        bytes: vec![0; tables::HEADER.size + effects::V2.size],
    };
    doc.bytes[..4].copy_from_slice(tables::SIGNATURE);
    doc.bytes[4..8].copy_from_slice(tables::VERSION);
    for (section, records) in rows.iter().enumerate() {
        let id = sections()[section].id;
        for (name, value) in &records[0] {
            let (base, field, path) = doc.locate(id, 0, name)?;
            record::restore(&mut doc.bytes, base, field, value, path)?;
        }
    }
    let (doc, _) = decode(&doc.bytes).map_err(|error| Diagnostic::error(Code::NotFormat, None, error.to_string()))?;
    doc.encode()
}

impl Doc {
    /// The original or edited bytes, including any unreadable tail.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the effect body is readable.
    #[must_use]
    pub fn readable(&self) -> bool {
        self.bytes.len() >= tables::HEADER.size + effects::V2.size
    }

    /// Location of the single effect, or unreadable when it is truncated.
    #[must_use]
    pub fn effects(&self) -> SectionState {
        if self.readable() {
            SectionState::Readable {
                offset: tables::HEADER.size,
                count: 1,
            }
        } else {
            SectionState::Unreadable
        }
    }

    /// Reads a field of one of the two fixed records.
    /// # Errors
    /// Refuses unknown fields, nonexistent records and unreadable sections.
    pub fn get(&self, section: SectionId, index: usize, name: &str) -> Result<Value, Diagnostic> {
        let (base, field, path) = self.locate(section, index, name)?;
        record::read(&self.bytes, base, field).ok_or_else(|| outside(path))
    }

    /// Edits a field using the shared integer, flag and character constraints.
    /// # Errors
    /// Refuses inaccessible fields, identity changes and values that do not fit.
    pub fn set(&mut self, section: SectionId, index: usize, name: &str, value: &Value) -> Result<(), Diagnostic> {
        let (base, field, path) = self.locate(section, index, name)?;
        record::write(&mut self.bytes, base, field, value, path)
    }

    /// Writes the fixed records, masking the flag bits declared by their schemas.
    /// # Errors
    /// Refuses while the effect is unreadable.
    pub fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        if !self.readable() {
            return Err(self.truncated());
        }
        let mut bytes = self.bytes.clone();
        record::mask_packed(
            &mut bytes[tables::HEADER.size..tables::HEADER.size + effects::V2.size],
            &effects::V2,
        );
        Ok(bytes)
    }

    /// Structural errors and the shared value warnings of readable fields.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut findings = Vec::new();
        let size = tables::HEADER.size + effects::V2.size;
        if self.bytes.len() > size {
            findings.push(Diagnostic::warning(
                Code::TrailingBytes,
                None,
                format!(
                    "{} trailing bytes after the EFF effect are preserved without interpretation",
                    self.bytes.len() - size
                ),
            ));
        }
        if self.readable() {
            record::value_findings(
                &self.bytes,
                tables::HEADER.size,
                &effects::V2,
                |name| Path {
                    section: SectionId::Effects,
                    index: Some(0),
                    field: Some(name),
                },
                &mut findings,
            );
        } else {
            findings.push(self.truncated());
        }
        findings
    }

    fn truncated(&self) -> Diagnostic {
        Diagnostic::error(
            Code::SectionOutsideFile,
            Some(section_path(SectionId::Effects)),
            format!(
                "EFF effect needs {} bytes at offset {}, file has {}",
                effects::V2.size,
                tables::HEADER.size,
                self.bytes.len()
            ),
        )
    }

    fn locate(
        &self,
        section: SectionId,
        index: usize,
        name: &str,
    ) -> Result<(usize, &'static Field, Path), Diagnostic> {
        let (base, layout): (usize, &Struct) = match section {
            SectionId::Header => (0, &tables::HEADER),
            SectionId::Effects => {
                if !self.readable() {
                    return Err(Diagnostic::error(
                        Code::SectionUnreadable,
                        Some(section_path(section)),
                        "EFF effect is unreadable".into(),
                    ));
                }
                (tables::HEADER.size, &effects::V2)
            }
            SectionId::Abilities
            | SectionId::KnownSpells
            | SectionId::SpellMemInfo
            | SectionId::MemorizedSpells
            | SectionId::Items
            | SectionId::ItemSlots
            | SectionId::Containers => return Err(no_record(section, index, 0)),
        };
        if index != 0 {
            return Err(no_record(section, index, 1));
        }
        let field = layout.field(name).ok_or_else(|| {
            Diagnostic::error(
                Code::UnknownField,
                Some(section_path(section)),
                format!("unknown field {name:?}"),
            )
        })?;
        let path = Path {
            section,
            index: Some(index),
            field: Some(field.name),
        };
        Ok((base, field, path))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn export_hash_covers_the_export_body() {
        assert_eq!(super::tables::EXPORT_HASH, super::tables::EXPORT_BODY_SHA256);
    }
}
