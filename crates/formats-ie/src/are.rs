//! ARE v1.0: field access over the header, containers and items, and container-item removal, edited in place as
//! WeiDU's macros edit it: the file keeps its own section order, and a removal moves the sections after it. No
//! TypeScript codec exists; round-trip identity over the installs and WeiDU's output after a mod are the oracles.

use crate::diagnostic::{Code, Diagnostic, Path, SectionId};
use crate::inplace::{Layout, RecordSection};
use crate::record::{self, as_i64, put, uint};
use crate::table::Struct;

pub use crate::inplace::{Refused, Value};

mod tables {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/are_tables.rs"));
}

use tables::{
    CONTAINER, CONTAINER_FIRST_ITEM, CONTAINER_ITEM_COUNT, CONTAINERS_COUNT, CONTAINERS_OFFSET, HEADER, ITEM,
    ITEMS_COUNT, ITEMS_OFFSET, SIGNATURE, SIGNATURE_FIELD, VERSION, VERSION_FIELD,
};

/// The hash of the spec export these tables were generated from.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// The ARE v1.0 header's wire layout.
#[must_use]
pub fn header_layout() -> &'static Struct {
    &HEADER
}

/// One area container record's wire layout.
#[must_use]
pub fn container_layout() -> &'static Struct {
    &CONTAINER
}

/// One area item record's wire layout.
#[must_use]
pub fn item_layout() -> &'static Struct {
    &ITEM
}

static LAYOUT: Layout = Layout {
    header: &HEADER,
    signature: (&SIGNATURE_FIELD, SIGNATURE),
    version: (&VERSION_FIELD, VERSION),
    sections: &[
        RecordSection {
            id: SectionId::Containers,
            offset: &CONTAINERS_OFFSET,
            count: &CONTAINERS_COUNT,
            record: &CONTAINER,
        },
        RecordSection {
            id: SectionId::Items,
            offset: &ITEMS_OFFSET,
            count: &ITEMS_COUNT,
            record: &ITEM,
        },
    ],
};

/// A record of an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The header.
    Header,
    /// Container `n`.
    Container(usize),
    /// Item `n` of the area's item table.
    Item(usize),
}

/// A decoded area: its bytes, in its own section order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    bytes: Vec<u8>,
}

/// Decodes an ARE v1.0 file. Refuses bytes that are not one; containers or items outside the file, and a
/// container whose item range leaves the item table, become diagnostics.
///
/// # Errors
///
/// [`Refused`] when the bytes are not an ARE v1.0 file.
pub fn decode(bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    let mut diagnostics = LAYOUT.decode(bytes)?;
    let doc = Doc { bytes: bytes.to_vec() };
    if diagnostics.is_empty() {
        diagnostics.extend(doc.range_findings());
    }
    Ok((doc, diagnostics))
}

const fn at(place: Place) -> Option<(SectionId, usize)> {
    match place {
        Place::Header => None,
        Place::Container(i) => Some((SectionId::Containers, i)),
        Place::Item(i) => Some((SectionId::Items, i)),
    }
}

impl Doc {
    /// The file's bytes, as edited.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// How many containers the area has.
    #[must_use]
    pub fn container_count(&self) -> Option<usize> {
        LAYOUT.count(&self.bytes, SectionId::Containers)
    }

    /// How many items the area's item table holds.
    #[must_use]
    pub fn item_count(&self) -> Option<usize> {
        LAYOUT.count(&self.bytes, SectionId::Items)
    }

    /// The range of the item table container `index` holds, as (first item, count).
    ///
    /// # Errors
    ///
    /// A diagnostic when the container does not exist or lies outside the file.
    pub fn container_items(&self, index: usize) -> Result<(usize, usize), Diagnostic> {
        let base = LAYOUT.record_base(&self.bytes, SectionId::Containers, index)?;
        let read = |field| {
            uint(&self.bytes, base, field).ok_or_else(|| record::outside(record::section_path(SectionId::Containers)))
        };
        Ok((read(&CONTAINER_FIRST_ITEM)?, read(&CONTAINER_ITEM_COUNT)?))
    }

    /// Reads a field.
    ///
    /// # Errors
    ///
    /// A diagnostic when the record or the field does not exist or lies outside the file.
    pub fn get(&self, place: Place, name: &str) -> Result<Value, Diagnostic> {
        let (base, field, path) = LAYOUT.locate(&self.bytes, at(place), name)?;
        record::read(&self.bytes, base, field).ok_or_else(|| record::outside(path))
    }

    /// Writes a field, after checking it may be set and the value fits.
    ///
    /// # Errors
    ///
    /// A diagnostic when the field cannot be addressed, is structure or identity, or the value does not fit it.
    pub fn set(&mut self, place: Place, name: &str, value: &Value) -> Result<(), Diagnostic> {
        let (base, field, path) = LAYOUT.locate(&self.bytes, at(place), name)?;
        record::write(&mut self.bytes, base, field, value, path)
    }

    /// Removes item `index` of the item table as WeiDU's `DELETE_AREA_ITEM` does for a container's item: the
    /// container holding it counts one fewer, every container starting after it starts one earlier, and the
    /// sections after the item table move back.
    ///
    /// # Errors
    ///
    /// A diagnostic when the item or a container does not exist or lies outside the file.
    pub fn remove_item(&mut self, index: usize) -> Result<(), Diagnostic> {
        LAYOUT.record_base(&self.bytes, SectionId::Items, index)?;
        for c in 0..self.container_count().unwrap_or(0) {
            let (first, count) = self.container_items(c)?;
            let base = LAYOUT.record_base(&self.bytes, SectionId::Containers, c)?;
            if (first..first + count).contains(&index) {
                put(&mut self.bytes[base..], &CONTAINER_ITEM_COUNT, as_i64(count - 1))?;
            } else if first > index {
                put(&mut self.bytes[base..], &CONTAINER_FIRST_ITEM, as_i64(first - 1))?;
            }
        }
        LAYOUT.delete_record(&mut self.bytes, SectionId::Items, index)
    }

    /// The bytes; an area keeps its own section order, so encoding is the edited file.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// Decode's findings over the edited bytes plus the spec's value checks.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut found = match decode(&self.bytes) {
            Ok((_, diagnostics)) => diagnostics,
            Err(refused) => return vec![Diagnostic::error(Code::NotFormat, None, refused.to_string())],
        };
        LAYOUT.value_findings(&self.bytes, &mut found);
        found
    }

    /// A container whose item range leaves the item table: the engine would read items past it.
    fn range_findings(&self) -> Vec<Diagnostic> {
        let items = self.item_count().unwrap_or(0);
        (0..self.container_count().unwrap_or(0))
            .filter_map(|c| {
                let (first, count) = self.container_items(c).ok()?;
                (first + count > items).then(|| {
                    Diagnostic::error(
                        Code::ItemRangeOutsideTable,
                        Some(Path {
                            section: SectionId::Containers,
                            index: Some(c),
                            field: Some(CONTAINER_FIRST_ITEM.name),
                        }),
                        format!("items {first}..{} past the {items} items of the area", first + count),
                    )
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::tables::{EXPORT_BODY_SHA256, EXPORT_HASH};

    #[test]
    fn export_hash_covers_the_export_body() {
        assert_eq!(EXPORT_HASH, EXPORT_BODY_SHA256);
    }
}
