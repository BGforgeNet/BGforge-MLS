//! Formats edited in place, as WeiDU's macros edit them: the file's bytes are kept in the order the file has its
//! sections, a record is removed by deleting its bytes, and every header offset the spec marks as a section offset
//! that lies past the edited section moves with it. Areas and stores order their sections differently from file to
//! file, so a fixed-order encoder could not round-trip them; this keeps each file's own order.

use std::fmt;

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::record::{self, no_record, outside, put, section_path, uint};
use crate::table::{Field, Role, Struct};

pub use crate::record::Value;

/// Why decode refused the bytes: they are not a file of the format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Fewer bytes than the header.
    TooShort {
        /// Bytes given.
        len: usize,
        /// Header size.
        need: usize,
    },
    /// The first four bytes are not the format's signature.
    Signature {
        /// The bytes found.
        found: Vec<u8>,
    },
    /// The version is not the one this decoder reads.
    Version {
        /// The bytes found.
        found: Vec<u8>,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, need } => write!(f, "{len} bytes, the header needs {need}"),
            Self::Signature { found } => write!(f, "signature {:?}", found.escape_ascii().to_string()),
            Self::Version { found } => write!(f, "version {:?}", found.escape_ascii().to_string()),
        }
    }
}

impl std::error::Error for Refused {}

/// A counted section of fixed-size records a format addresses by index.
#[derive(Debug)]
pub(crate) struct RecordSection {
    pub(crate) id: SectionId,
    pub(crate) offset: &'static Field,
    pub(crate) count: &'static Field,
    pub(crate) record: &'static Struct,
}

/// A format's header, identity and record sections.
#[derive(Debug)]
pub(crate) struct Layout {
    pub(crate) header: &'static Struct,
    pub(crate) signature: (&'static Field, &'static [u8]),
    pub(crate) version: (&'static Field, &'static [u8]),
    pub(crate) sections: &'static [RecordSection],
}

impl Layout {
    /// Refuses bytes that are not the format; otherwise reports each record section that lies outside the file.
    /// A section with no records is never read, so its stored offset is not checked, as for ITM and CRE.
    pub(crate) fn decode(&self, bytes: &[u8]) -> Result<Vec<Diagnostic>, Refused> {
        if bytes.len() < self.header.size {
            return Err(Refused::TooShort {
                len: bytes.len(),
                need: self.header.size,
            });
        }
        let found = |field: &Field| {
            bytes
                .get(field.offset..field.offset + field.kind.size())
                .unwrap_or_default()
        };
        if found(self.signature.0) != self.signature.1 {
            return Err(Refused::Signature {
                found: found(self.signature.0).to_vec(),
            });
        }
        if found(self.version.0) != self.version.1 {
            return Err(Refused::Version {
                found: found(self.version.0).to_vec(),
            });
        }
        let mut diagnostics = Vec::new();
        for section in self.sections {
            let (Some(offset), Some(count)) = (uint(bytes, 0, section.offset), uint(bytes, 0, section.count)) else {
                continue;
            };
            let end = count
                .checked_mul(section.record.size)
                .and_then(|len| len.checked_add(offset));
            if count > 0 && end.is_none_or(|end| end > bytes.len()) {
                diagnostics.push(Diagnostic::error(
                    Code::SectionOutsideFile,
                    Some(section_path(section.id)),
                    format!(
                        "{count} {:?} records of {:#x} bytes at {offset:#x} extend past the end of the file ({:#x})",
                        section.id,
                        section.record.size,
                        bytes.len()
                    ),
                ));
            }
        }
        Ok(diagnostics)
    }

    pub(crate) fn section(&self, id: SectionId) -> Option<&RecordSection> {
        self.sections.iter().find(|s| s.id == id)
    }

    /// How many records a section holds.
    pub(crate) fn count(&self, bytes: &[u8], id: SectionId) -> Option<usize> {
        uint(bytes, 0, self.section(id)?.count)
    }

    /// The byte offset of record `index` of a section, checked against the count and the file.
    pub(crate) fn record_base(&self, bytes: &[u8], id: SectionId, index: usize) -> Result<usize, Diagnostic> {
        let section = self.section(id).ok_or_else(|| {
            Diagnostic::error(Code::UnknownField, Some(section_path(id)), format!("no {id:?} section"))
        })?;
        let (offset, count) = (
            uint(bytes, 0, section.offset).ok_or_else(|| outside(section_path(id)))?,
            uint(bytes, 0, section.count).ok_or_else(|| outside(section_path(id)))?,
        );
        if index >= count {
            return Err(no_record(id, index, count));
        }
        let base = offset + index * section.record.size;
        if base + section.record.size > bytes.len() {
            return Err(outside(section_path(id)));
        }
        Ok(base)
    }

    /// The record base, its layout and the path naming `name` in it.
    pub(crate) fn locate(
        &self,
        bytes: &[u8],
        place: Option<(SectionId, usize)>,
        name: &str,
    ) -> Result<(usize, &'static Field, Path), Diagnostic> {
        let (base, layout, path) = match place {
            None => (0, self.header, section_path(SectionId::Header)),
            Some((id, index)) => {
                let base = self.record_base(bytes, id, index)?;
                let section = self.section(id).ok_or_else(|| no_record(id, index, 0))?;
                let path = Path {
                    section: id,
                    index: Some(index),
                    field: None,
                };
                (base, section.record, path)
            }
        };
        let field = layout.field(name).ok_or_else(|| {
            Diagnostic::error(
                Code::UnknownField,
                None,
                format!("the {} record has no field {name:?}", layout.name),
            )
        })?;
        Ok((
            base,
            field,
            Path {
                field: Some(field.name),
                ..path
            },
        ))
    }

    /// Deletes record `index` of a section: its bytes go, its count drops by one, and every header section offset
    /// past the section's start moves back by one record, as WeiDU's removal macros move them.
    pub(crate) fn delete_record(&self, bytes: &mut Vec<u8>, id: SectionId, index: usize) -> Result<(), Diagnostic> {
        let base = self.record_base(bytes, id, index)?;
        let section = self.section(id).ok_or_else(|| no_record(id, index, 0))?;
        let start = uint(bytes, 0, section.offset).ok_or_else(|| outside(section_path(id)))?;
        let count = uint(bytes, 0, section.count).ok_or_else(|| outside(section_path(id)))?;
        let size = section.record.size;
        bytes.drain(base..base + size);
        put(bytes, section.count, record::as_i64(count - 1))?;
        for field in self.header.fields.iter().filter(|f| f.role == Role::DerivedOffset) {
            if let Some(at) = uint(bytes, 0, field)
                && at > start
            {
                put(bytes, field, record::as_i64(at - size))?;
            }
        }
        Ok(())
    }

    /// The spec's value checks over the header and every record of the record sections.
    pub(crate) fn value_findings(&self, bytes: &[u8], found: &mut Vec<Diagnostic>) {
        let header_path = |field| Path {
            section: SectionId::Header,
            index: None,
            field: Some(field),
        };
        record::value_findings(bytes, 0, self.header, header_path, found);
        for section in self.sections {
            for i in 0..self.count(bytes, section.id).unwrap_or(0) {
                let Ok(base) = self.record_base(bytes, section.id, i) else {
                    continue;
                };
                let path = |field| Path {
                    section: section.id,
                    index: Some(i),
                    field: Some(field),
                };
                record::value_findings(bytes, base, section.record, path, found);
            }
        }
    }
}
