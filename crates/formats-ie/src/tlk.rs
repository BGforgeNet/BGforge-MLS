//! TLK V1 raw records, tolerant byte reads and byte-preserving append.

use std::{fmt, ops::Range};

/// The checked-in layout and compatibility policies.
pub const SPEC: &str = include_str!("../spec/tlk.json");
/// Fixed header size.
pub const HEADER: usize = 18;
/// Fixed entry size.
pub const ENTRY: usize = 26;

/// A recoverable fault in a raw table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Stable diagnostic code.
    pub code: &'static str,
    /// Affected strref, or the whole table.
    pub index: Option<usize>,
    /// Explanation including the offending extent.
    pub message: String,
}

/// A refused identity, invalid argument or unsafe write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Wrong identity or incomplete fixed header.
    NotTlk,
    /// An unreadable record or unsafe layout.
    Unreadable(Issue),
    /// An output field would overflow.
    Overflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTlk => f.write_str("Not a TLK V1 file"),
            Self::Unreadable(issue) => f.write_str(&issue.message),
            Self::Overflow => f.write_str("TLK output exceeds a 32-bit field"),
        }
    }
}
impl std::error::Error for Error {}

/// All raw entry fields; none are normalized for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Unmodified flags.
    pub flags: u16,
    /// All eight sound bytes, including trailing and non-text bytes.
    pub sound: [u8; 8],
    /// Raw volume variance word.
    pub volume: u32,
    /// Raw pitch variance word.
    pub pitch: u32,
    /// Offset relative to the header's string-data offset.
    pub offset: u32,
    /// Declared byte length.
    pub length: u32,
}

/// One owned raw file. Display caches belong to its consumer and never replace these bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tlk {
    bytes: Vec<u8>,
    file_size: usize,
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn fault(index: Option<usize>, message: String) -> Error {
    Error::Unreadable(Issue {
        code: "unreadable",
        index,
        message,
    })
}

/// Decodes a complete raw entry, or returns None for a truncated record.
#[must_use]
pub fn read_entry(bytes: &[u8]) -> Option<Entry> {
    let b = bytes.get(..ENTRY)?;
    Some(Entry {
        flags: u16::from_le_bytes([b[0], b[1]]),
        sound: b[2..10].try_into().ok()?,
        volume: word(b, 10),
        pitch: word(b, 14),
        offset: word(b, 18),
        length: word(b, 22),
    })
}

impl Tlk {
    /// Opens a table. Only identity and a short fixed header refuse the read.
    ///
    /// # Errors
    /// Returns NotTlk for a wrong signature/version or incomplete fixed header.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, Error> {
        if bytes.len() < HEADER || &bytes[..4] != b"TLK " || &bytes[4..6] != b"V1" {
            return Err(Error::NotTlk);
        }
        let file_size = bytes.len();
        Ok(Self { bytes, file_size })
    }

    /// Opens a header and entry-table prefix backed by an external immutable file.
    ///
    /// # Errors
    /// Refuses only an incomplete or wrong fixed header, or an impossible supplied prefix size.
    pub fn parse_index(bytes: Vec<u8>, file_size: usize) -> Result<Self, Error> {
        let mut table = Self::parse(bytes)?;
        if table.bytes.len() > file_size {
            return Err(fault(None, "TLK index exceeds file size".to_owned()));
        }
        table.file_size = file_size;
        Ok(table)
    }

    /// The unmodified file, including gaps and trailing bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Declared entry count, even if the table is truncated.
    #[must_use]
    pub fn count(&self) -> usize {
        word(&self.bytes, 10) as usize
    }

    /// The raw language identifier; it does not select an encoding.
    #[must_use]
    pub fn language_id(&self) -> u16 {
        u16::from_le_bytes([self.bytes[8], self.bytes[9]])
    }

    /// The raw string-data offset.
    #[must_use]
    pub fn strings_offset(&self) -> usize {
        word(&self.bytes, 14) as usize
    }

    /// A raw record, absent when out of range or truncated.
    #[must_use]
    pub fn entry(&self, index: usize) -> Option<Entry> {
        if index >= self.count() {
            return None;
        }
        let start = index.checked_mul(ENTRY)?.checked_add(HEADER)?;
        let b = self.bytes.get(start..start.checked_add(ENTRY)?)?;
        read_entry(b)
    }

    fn range(&self, index: usize, entry: &Entry) -> Result<Range<usize>, Error> {
        let start = self
            .strings_offset()
            .checked_add(entry.offset as usize)
            .ok_or_else(|| fault(Some(index), "TLK text offset overflows".to_owned()))?;
        let end = start
            .checked_add(entry.length as usize)
            .ok_or_else(|| fault(Some(index), "TLK text length overflows".to_owned()))?;
        if end > self.file_size {
            return Err(fault(
                Some(index),
                format!(
                    "TLK entry {index} text region [{start}, {end}) exceeds file size {}",
                    self.file_size
                ),
            ));
        }
        Ok(start..end)
    }

    /// Raw text, ignoring display flags and NULs. Missing or unreadable entries return None.
    #[must_use]
    pub fn text(&self, index: usize) -> Option<&[u8]> {
        let entry = self.entry(index)?;
        self.bytes.get(self.range(index, &entry).ok()?)
    }

    /// The display byte range, empty for no-text entries and absent past the count.
    ///
    /// # Errors
    /// Reports an in-range truncated record or a text range outside the backing file.
    pub fn display_range(&self, index: usize) -> Result<Option<Range<usize>>, Error> {
        if index >= self.count() {
            return Ok(None);
        }
        let entry = self
            .entry(index)
            .ok_or_else(|| fault(Some(index), format!("TLK entry {index} is truncated")))?;
        self.range_for_entry(index, &entry)
    }

    /// Resolves a positioned entry read without retaining a sparse file or a whole entry table.
    ///
    /// # Errors
    /// Reports a truncated entry or text outside the declared backing file.
    pub fn external_range(&self, index: usize, bytes: &[u8]) -> Result<Option<Range<usize>>, Error> {
        if index >= self.count() {
            return Ok(None);
        }
        let entry = read_entry(bytes).ok_or_else(|| fault(Some(index), format!("TLK entry {index} is truncated")))?;
        self.range_for_entry(index, &entry)
    }

    fn range_for_entry(&self, index: usize, entry: &Entry) -> Result<Option<Range<usize>>, Error> {
        if entry.flags & 1 == 0 || entry.length == 0 {
            return Ok(Some(0..0));
        }
        self.range(index, entry).map(Some)
    }

    /// Raw text including NULs, regardless of flags; absent past the table.
    ///
    /// # Errors
    /// An in-range unreadable entry returns a diagnostic instead of discarding the table.
    pub fn read(&self, index: usize) -> Result<Option<&[u8]>, Error> {
        if index >= self.count() {
            return Ok(None);
        }
        let entry = self
            .entry(index)
            .ok_or_else(|| fault(Some(index), format!("TLK entry {index} is truncated")))?;
        let range = self.range(index, &entry)?;
        let bytes = self
            .bytes
            .get(range)
            .ok_or_else(|| fault(Some(index), "TLK text is not loaded".to_owned()))?;
        Ok(Some(bytes))
    }

    /// Checks all available records without allocating by the declared count.
    #[must_use]
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let available = (self.bytes.len() - HEADER) / ENTRY;
        let table_end = self.count().checked_mul(ENTRY).and_then(|n| n.checked_add(HEADER));
        if table_end.is_none_or(|end| end > self.file_size) {
            issues.push(Issue {
                code: "unreadable",
                index: None,
                message: "TLK entry table exceeds file size".to_owned(),
            });
        } else if table_end.is_some_and(|end| end > self.bytes.len()) {
            issues.push(Issue {
                code: "not-loaded",
                index: None,
                message: "TLK entry table is not loaded".to_owned(),
            });
        }
        if self.strings_offset() > self.file_size || table_end.is_none_or(|end| end > self.strings_offset()) {
            issues.push(Issue {
                code: "unreadable",
                index: None,
                message: "TLK string-data offset is outside the file or overlaps the entry table".to_owned(),
            });
        }
        for index in 0..self.count().min(available) {
            if let Some(entry) = self.entry(index)
                && let Err(error) = self.range(index, &entry)
            {
                match error {
                    Error::Unreadable(issue) => issues.push(issue),
                    Error::Overflow => issues.push(Issue {
                        code: "unreadable",
                        index: Some(index),
                        message: "TLK text offset overflows".to_owned(),
                    }),
                    Error::NotTlk => unreachable!(),
                }
            }
        }
        issues
    }

    /// Encodes an unchanged, safe layout byte-for-byte.
    ///
    /// # Errors
    /// Refuses layouts with unreadable records or unsafe string-data offsets.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.bytes.len() != self.file_size {
            return Err(fault(None, "TLK bytes are not fully loaded".to_owned()));
        }
        if let Some(issue) = self.validate().into_iter().next() {
            return Err(Error::Unreadable(issue));
        }
        Ok(self.bytes.clone())
    }

    /// Reuses the first exact raw string with zero sound bytes, or appends a flags-7 record.
    ///
    /// # Errors
    /// Refuses unsafe layouts or output overflow before changing any bytes.
    pub fn append(&mut self, text: &[u8]) -> Result<usize, Error> {
        if self.bytes.len() != self.file_size {
            return Err(fault(None, "TLK bytes are not fully loaded".to_owned()));
        }
        if let Some(issue) = self.validate().into_iter().next() {
            return Err(Error::Unreadable(issue));
        }
        let count = self.count();
        for index in 0..count {
            if self.entry(index).is_some_and(|e| e.sound == [0; 8]) && self.text(index) == Some(text) {
                return Ok(index);
            }
        }
        let strings = self.strings_offset();
        let new_count = u32::try_from(count.checked_add(1).ok_or(Error::Overflow)?).map_err(|_| Error::Overflow)?;
        let new_strings =
            u32::try_from(strings.checked_add(ENTRY).ok_or(Error::Overflow)?).map_err(|_| Error::Overflow)?;
        let offset = u32::try_from(self.bytes.len() - strings).map_err(|_| Error::Overflow)?;
        let length = u32::try_from(text.len()).map_err(|_| Error::Overflow)?;
        self.bytes
            .len()
            .checked_add(ENTRY)
            .and_then(|n| n.checked_add(text.len()))
            .filter(|n| u32::try_from(*n).is_ok())
            .ok_or(Error::Overflow)?;
        let mut entry = [0; ENTRY];
        entry[..2].copy_from_slice(&7_u16.to_le_bytes());
        entry[18..22].copy_from_slice(&offset.to_le_bytes());
        entry[22..26].copy_from_slice(&length.to_le_bytes());
        self.bytes.splice(HEADER + count * ENTRY..HEADER + count * ENTRY, entry);
        self.bytes.extend_from_slice(text);
        self.bytes[10..14].copy_from_slice(&new_count.to_le_bytes());
        self.bytes[14..18].copy_from_slice(&new_strings.to_le_bytes());
        self.file_size = self.bytes.len();
        Ok(count)
    }
}
