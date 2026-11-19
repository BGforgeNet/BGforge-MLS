//! SPL v1 tables over the shared header, ability and effect document.
use crate::diagnostic::Diagnostic;
use crate::ie_common;
pub use crate::ie_common::{Doc, Owner, Place, Refused, SectionInfo, SectionState, Value};
use crate::table::Struct;
use std::collections::BTreeMap;

mod tables {
    use crate::table::{Field, Int, Kind, Role, Struct};
    include!(concat!(env!("OUT_DIR"), "/spl_tables.rs"));
}

/// Hash of the generated wire specification.
pub const SPEC_HASH: &str = tables::EXPORT_HASH;

/// The SPL v1 header's wire layout.
#[must_use]
pub fn header_layout() -> &'static Struct {
    tables::TABLES.header
}

/// One spell ability record's wire layout.
#[must_use]
pub fn ability_layout() -> &'static Struct {
    tables::TABLES.ability
}

/// One v1 effect record's wire layout.
#[must_use]
pub fn effect_layout() -> &'static Struct {
    tables::TABLES.effect
}

/// Header, abilities and effects in host section order.
#[must_use]
pub fn sections() -> [SectionInfo; 3] {
    ie_common::sections(&tables::TABLES)
}

/// Constructs a document from boundary field values, deriving offsets and the ability count.
/// # Errors
/// Refuses invalid values, section shapes or a document larger than 256 KiB.
pub fn create(sections: &[Vec<BTreeMap<String, Value>>]) -> Result<Vec<u8>, Diagnostic> {
    ie_common::create(&tables::TABLES, sections)
}

/// Reads a v1 document, retaining readable sections and reporting damaged ones.
/// # Errors
/// Refuses bytes shorter than the header or with the wrong signature or version.
pub fn decode(bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Refused> {
    ie_common::decode(&tables::TABLES, bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn export_hash_covers_the_export_body() {
        assert_eq!(super::tables::EXPORT_HASH, super::tables::EXPORT_BODY_SHA256);
    }
}
