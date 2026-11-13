//! Diagnostics: what decode found wrong with a file, and why a setter refused a value.

use std::fmt;

/// How much a diagnostic matters: an error blocks a write, a warning never does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The file is structurally wrong, or an operation was refused.
    Error,
    /// A value is outside what the spec declares, but the file stays usable.
    Warning,
}

/// The closed set of diagnostic codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// A section's records extend past the end of the file; the section is unreadable.
    SectionOutsideFile,
    /// A section with no records stores an offset outside the file: nothing is read there, so the file stays
    /// usable, but the offset is not one a writer would produce.
    EmptySectionOffsetOutsideFile,
    /// The effects region is not a whole number of effect records; the section is unreadable.
    EffectsMisaligned,
    /// Bytes follow the fixed records. They are preserved without interpretation.
    TrailingBytes,
    /// An effect range of the header or an ability points past the effect list.
    EffectRangeOutsideList,
    /// An area container's range of the item table runs past its end.
    ItemRangeOutsideTable,
    /// The record has no field of that name.
    UnknownField,
    /// The record index is past the section's count.
    IndexOutOfRange,
    /// The section could not be read, so its records cannot be addressed.
    SectionUnreadable,
    /// The field is structure the core maintains, or the format's identity.
    ReadOnly,
    /// The value has the wrong shape for the field (a number for a string field, a wrong element count).
    WrongKind,
    /// The value does not fit the field's codec.
    OutOfRange,
    /// The bytes are not a valid string for the field: longer than it, or not printable ASCII.
    Charset,
    /// A structure operation would leave the effect ranges overlapping, out of order, or with an effect no range
    /// owns; the operation is refused.
    EffectPartition,
    /// Memorized spells have overlapping, incomplete or out-of-bounds ownership.
    MemorizationPartition,
    /// The file would grow past what its count and offset fields can store.
    TooLarge,
    /// The bytes are not a file of the format at all (signature, version or header size).
    NotFormat,
    /// A value is not one the field's closed enum lists.
    EnumUnknown,
    /// A value lies outside the bounds the spec declares for the field.
    Domain,
}

impl Code {
    /// The code as reported across the boundary.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SectionOutsideFile => "section-outside-file",
            Self::EmptySectionOffsetOutsideFile => "empty-section-offset-outside-file",
            Self::EffectsMisaligned => "effects-misaligned",
            Self::TrailingBytes => "trailing-bytes",
            Self::EffectRangeOutsideList => "effect-range-outside-list",
            Self::ItemRangeOutsideTable => "item-range-outside-table",
            Self::UnknownField => "unknown-field",
            Self::IndexOutOfRange => "index-out-of-range",
            Self::SectionUnreadable => "section-unreadable",
            Self::ReadOnly => "readonly",
            Self::WrongKind => "wrong-kind",
            Self::OutOfRange => "out-of-range",
            Self::Charset => "charset",
            Self::EffectPartition => "effect-partition",
            Self::MemorizationPartition => "memorization-partition",
            Self::TooLarge => "too-large",
            Self::NotFormat => "not-format",
            Self::EnumUnknown => "enum-unknown",
            Self::Domain => "domain",
        }
    }
}

/// A section of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionId {
    /// The fixed header.
    Header,
    /// The ability (extended header) records.
    Abilities,
    /// The flat effect (feature block) list.
    Effects,
    /// A creature's known spells.
    KnownSpells,
    /// A creature's spell-memorization records.
    SpellMemInfo,
    /// A creature's memorized spells.
    MemorizedSpells,
    /// A creature's item table.
    Items,
    /// A creature's item-slot block.
    ItemSlots,
    /// An area's containers.
    Containers,
}

impl SectionId {
    /// The section's name in a canonical-document path and across the boundary.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Abilities => "abilities",
            Self::Effects => "effects",
            Self::KnownSpells => "knownSpells",
            Self::SpellMemInfo => "spellMemInfo",
            Self::MemorizedSpells => "memorizedSpells",
            Self::Items => "items",
            Self::ItemSlots => "itemSlots",
            Self::Containers => "containers",
        }
    }
}

/// Where a diagnostic applies: a section, optionally one record of it, optionally one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Path {
    /// The section.
    pub section: SectionId,
    /// The record index within the section; `None` for the header or the whole section.
    pub index: Option<usize>,
    /// The field name.
    pub field: Option<&'static str>,
}

/// One finding about a file or one refused operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error or warning.
    pub severity: Severity,
    /// What kind of finding.
    pub code: Code,
    /// Where; `None` for the whole file.
    pub path: Option<Path>,
    /// Human-readable detail with the values involved.
    pub message: String,
}

impl Diagnostic {
    pub(crate) fn error(code: Code, path: Option<Path>, message: String) -> Self {
        Self {
            severity: Severity::Error,
            code,
            path,
            message,
        }
    }

    pub(crate) fn warning(code: Code, path: Option<Path>, message: String) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            path,
            message,
        }
    }
}

impl fmt::Display for Path {
    /// `header.price`, `abilities[1].range`, `effects` (a whole section), as a canonical-document path reads.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.section.as_str())?;
        if let Some(index) = self.index {
            write!(f, "[{index}]")?;
        }
        if let Some(field) = self.field {
            write!(f, ".{field}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for Diagnostic {}
