//! TLK V1 (`dialog.tlk`): read entries by strref and append strings in place, as WeiDU's `SAY` appends them: the new
//! 26-byte entries go after the entry table, their text after the string data, and the header's count and string
//! offset move. The rest of the file keeps its bytes.

#[derive(Debug)]
pub enum Error {
    Tlk { reason: String },
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tlk { reason } => f.write_str(reason),
        }
    }
}

const HEADER: usize = 18;
const ENTRY: usize = 26;

/// The flags WeiDU's `SAY` gives a new string: text, sound and standard-token bits.
const SAY_FLAGS: u16 = 7;

/// A string table, its bytes as edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tlk {
    bytes: Vec<u8>,
}

fn malformed(reason: String) -> Error {
    Error::Tlk { reason }
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn write_u32(b: &mut [u8], at: usize, value: usize) -> Result<(), Error> {
    let value = u32::try_from(value).map_err(|_| malformed(format!("{value} does not fit a TLK field")))?;
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

impl Tlk {
    /// Parses a TLK V1 file, checking the entry table and every entry's text lie inside it.
    ///
    /// # Errors
    /// [`Error::Tlk`] when the signature is not `TLK V1` or a table or text runs past the end.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, Error> {
        if bytes.len() < HEADER || &bytes[..8] != b"TLK V1  " {
            return Err(malformed("not a TLK V1 file".to_owned()));
        }
        let tlk = Self { bytes };
        let (count, strings) = (tlk.count(), tlk.strings_offset());
        if HEADER + count * ENTRY > tlk.bytes.len() || strings > tlk.bytes.len() {
            return Err(malformed(format!(
                "{count} entries or string data at {strings:#x} run past the end"
            )));
        }
        for strref in 0..count {
            if tlk.text_range(strref).is_none() {
                return Err(malformed(format!("entry {strref}'s text runs past the end")));
            }
        }
        Ok(tlk)
    }

    /// How many entries the table holds.
    #[must_use]
    pub fn count(&self) -> usize {
        u32_at(&self.bytes, 10)
    }

    fn strings_offset(&self) -> usize {
        u32_at(&self.bytes, 14)
    }

    fn text_range(&self, strref: usize) -> Option<std::ops::Range<usize>> {
        let entry = HEADER + strref * ENTRY;
        let start = self.strings_offset().checked_add(u32_at(&self.bytes, entry + 18))?;
        let end = start.checked_add(u32_at(&self.bytes, entry + 22))?;
        (end <= self.bytes.len()).then_some(start..end)
    }

    /// The text of entry `strref`, or `None` past the table.
    #[must_use]
    pub fn text(&self, strref: usize) -> Option<&[u8]> {
        if strref >= self.count() {
            return None;
        }
        self.bytes.get(self.text_range(strref)?)
    }

    /// Appends `text` and returns its strref, or the strref of the first entry already holding exactly that text
    /// and no sound, as WeiDU's `SAY` reuses one.
    ///
    /// # Errors
    /// [`Error::Tlk`] when an offset or count no longer fits its 32-bit field.
    pub fn append(&mut self, text: &[u8]) -> Result<usize, Error> {
        let count = self.count();
        let silent = |strref: usize| {
            let entry = HEADER + strref * ENTRY;
            self.bytes[entry + 2..entry + 10].iter().all(|&b| b == 0)
        };
        if let Some(existing) = (0..count).find(|&strref| silent(strref) && self.text(strref) == Some(text)) {
            return Ok(existing);
        }
        let strings = self.strings_offset();
        let string_offset = self.bytes.len() - strings;
        let mut entry = vec![0; ENTRY];
        entry[..2].copy_from_slice(&SAY_FLAGS.to_le_bytes());
        write_u32(&mut entry, 18, string_offset)?;
        write_u32(&mut entry, 22, text.len())?;
        let at = HEADER + count * ENTRY;
        self.bytes.splice(at..at, entry);
        self.bytes.extend_from_slice(text);
        write_u32(&mut self.bytes, 10, count + 1)?;
        write_u32(&mut self.bytes, 14, strings + ENTRY)?;
        Ok(count)
    }

    /// The file's bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tlk(texts: &[&[u8]]) -> Tlk {
        let mut bytes = b"TLK V1  \0\0".to_vec();
        bytes.extend(u32::try_from(texts.len()).unwrap_or(0).to_le_bytes());
        bytes.extend(u32::try_from(HEADER + texts.len() * ENTRY).unwrap_or(0).to_le_bytes());
        let mut offset = 0;
        for text in texts {
            let mut entry = vec![0; ENTRY];
            entry[0] = 1;
            entry[18..22].copy_from_slice(&u32::try_from(offset).unwrap_or(0).to_le_bytes());
            entry[22..26].copy_from_slice(&u32::try_from(text.len()).unwrap_or(0).to_le_bytes());
            bytes.extend(entry);
            offset += text.len();
        }
        for text in texts {
            bytes.extend_from_slice(text);
        }
        match Tlk::parse(bytes) {
            Ok(tlk) => tlk,
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn an_appended_string_gets_the_next_strref_and_moves_the_string_data() {
        let mut t = tlk(&[b"zero", b"one"]);
        assert_eq!(t.append(b"two").ok(), Some(2));
        assert_eq!(t.count(), 3);
        assert_eq!(
            [t.text(0), t.text(1), t.text(2)],
            [Some(&b"zero"[..]), Some(&b"one"[..]), Some(&b"two"[..])]
        );
        assert_eq!(t.bytes()[HEADER + 2 * ENTRY], 7);
    }

    #[test]
    fn an_identical_string_is_reused() {
        let mut t = tlk(&[b"zero", b"one"]);
        assert_eq!(t.append(b"one").ok(), Some(1));
        assert_eq!(t.count(), 2);
    }

    #[test]
    fn a_table_whose_text_runs_past_the_end_is_refused() {
        let mut bytes = tlk(&[b"zero"]).bytes().to_vec();
        bytes.truncate(bytes.len() - 1);
        assert!(Tlk::parse(bytes).is_err());
    }
}
