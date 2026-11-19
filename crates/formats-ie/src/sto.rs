//! STO v1.0: field access over the header and the items for sale, and item removal, edited in place as WeiDU's
//! macros edit it: the file keeps its own section order, and a removal moves the sections after it. No TypeScript
//! codec exists; round-trip identity over the installs and WeiDU's output after a mod are the oracles.

use crate::diagnostic::{Diagnostic, SectionId};
use crate::inplace::{Layout, RecordSection};
use crate::record;
use crate::table::Struct;

pub use crate::inplace::{Refused, Value};

mod tables {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/sto_tables.rs"));
}

use tables::{HEADER, ITEM, ITEMS_COUNT, ITEMS_OFFSET, SIGNATURE, SIGNATURE_FIELD, VERSION, VERSION_FIELD};

/// The hash of the spec export these tables were generated from.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// The STO v1.0 header's wire layout.
#[must_use]
pub fn header_layout() -> &'static Struct {
    &HEADER
}

/// One item-for-sale record's wire layout.
#[must_use]
pub fn item_layout() -> &'static Struct {
    &ITEM
}

static LAYOUT: Layout = Layout {
    header: &HEADER,
    signature: (&SIGNATURE_FIELD, SIGNATURE),
    version: (&VERSION_FIELD, VERSION),
    sections: &[RecordSection {
        id: SectionId::Items,
        offset: &ITEMS_OFFSET,
        count: &ITEMS_COUNT,
        record: &ITEM,
    }],
};

/// A record of a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The header.
    Header,
    /// Item for sale `n`.
    Item(usize),
}

/// A decoded store: its bytes, in its own section order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    bytes: Vec<u8>,
}

/// Decodes a STO v1.0 file. Refuses bytes that are not one; items for sale outside the file become a diagnostic.
///
/// # Errors
///
/// [`Refused`] when the bytes are not a STO v1.0 file.
pub fn decode(bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    let diagnostics = LAYOUT.decode(bytes)?;
    Ok((Doc { bytes: bytes.to_vec() }, diagnostics))
}

const fn at(place: Place) -> Option<(SectionId, usize)> {
    match place {
        Place::Header => None,
        Place::Item(i) => Some((SectionId::Items, i)),
    }
}

impl Doc {
    /// The file's bytes, as edited.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// How many items are for sale.
    #[must_use]
    pub fn item_count(&self) -> Option<usize> {
        LAYOUT.count(&self.bytes, SectionId::Items)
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

    /// Removes item for sale `index`; the sections after it move back.
    ///
    /// # Errors
    ///
    /// A diagnostic when the item does not exist or lies outside the file.
    pub fn remove_item(&mut self, index: usize) -> Result<(), Diagnostic> {
        LAYOUT.delete_record(&mut self.bytes, SectionId::Items, index)
    }

    /// The bytes; a store keeps its own section order, so encoding is the edited file.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// Decode's findings over the edited bytes plus the spec's value checks.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut found = match LAYOUT.decode(&self.bytes) {
            Ok(diagnostics) => diagnostics,
            Err(refused) => {
                return vec![Diagnostic::error(
                    crate::diagnostic::Code::NotFormat,
                    None,
                    refused.to_string(),
                )];
            }
        };
        LAYOUT.value_findings(&self.bytes, &mut found);
        found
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
