//! Resource-type codes and file extensions (IESDP's resType table), generated from the TypeScript table.

include!(concat!(env!("OUT_DIR"), "/resource_types.rs"));

/// The TIS (tileset) type: located by the KEY's tileset index, not its file index.
pub const TIS: u16 = 0x03eb;

/// Lowercase extension for a resource type, or `None` for an unknown code.
#[must_use]
pub fn ext_of(ty: u16) -> Option<&'static str> {
    RESOURCE_TYPES.iter().find(|(code, _)| *code == ty).map(|(_, ext)| *ext)
}

/// Resource type for an extension, case ignored, or `None` for an unknown one.
#[must_use]
pub fn type_of(ext: &str) -> Option<u16> {
    RESOURCE_TYPES
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(ext))
        .map(|(code, _)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tis_is_the_tables_tis() {
        assert_eq!(type_of("TIS"), Some(TIS));
        assert_eq!(ext_of(TIS), Some("tis"));
        assert_eq!(type_of("nope"), None);
    }
}
