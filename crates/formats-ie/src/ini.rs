//! Source-preserving INI declarations. Interpretation belongs to each consumer.

use crate::text_resource::{Encoding, Source};

/// One assignment, including duplicates and unknown keys, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Lowercase section name, or empty before any header.
    pub section: String,
    /// Lowercase key, without surrounding whitespace.
    pub key: String,
    /// Value without surrounding whitespace. Inline comments remain literal.
    pub value: String,
}

/// Original bytes and the ordered declaration view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// Shared text decoding and byte retention.
    pub source: Source,
    /// Headers in source order, including repeats and unknown names.
    pub sections: Vec<String>,
    /// Every assignment in source order.
    pub entries: Vec<Entry>,
}

impl Document {
    /// Decode installed INI bytes without applying table encryption.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Self {
        let source = Source::decode(bytes, Encoding::Windows1252, false);
        let mut sections = Vec::new();
        let mut entries = Vec::new();
        let mut current = String::new();
        for raw in source.text.split('\n') {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            if let Some(header) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
                && !header.is_empty()
            {
                current = header.to_lowercase();
                sections.push(current.clone());
            } else if let Some((key, value)) = line.split_once('=') {
                entries.push(Entry {
                    section: current.clone(),
                    key: key.trim().to_lowercase(),
                    value: value.trim().into(),
                });
            }
        }
        Self {
            source,
            sections,
            entries,
        }
    }

    /// Find the last assignment, matching section and key without case.
    #[must_use]
    pub fn value(&self, section: &str, key: &str) -> Option<&str> {
        let section = section.to_lowercase();
        let key = key.to_lowercase();
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.section == section && entry.key == key)
            .map(|entry| entry.value.as_str())
    }
}
