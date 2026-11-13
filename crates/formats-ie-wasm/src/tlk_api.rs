//! TLK wire records behind owned handles. Hosts own character decoding and search.
use crate::{json, parse};
use formats_ie::{
    store::Failure,
    tlk::{self, Tlk},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Monotonic handles are never reused, so a freed handle cannot alias another table.
#[derive(Debug, Default)]
pub(super) struct Tables {
    next: u32,
    tables: BTreeMap<u32, Tlk>,
    warmed: bool,
}
#[derive(Debug, Serialize)]
struct Diagnostic {
    severity: &'static str,
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<Path>,
}
#[derive(Debug, Serialize)]
struct Path {
    section: u32,
    index: usize,
}
fn diagnostic(issue: tlk::Issue) -> Diagnostic {
    Diagnostic {
        severity: if issue.code == "not-loaded" { "warning" } else { "error" },
        code: issue.code,
        message: issue.message,
        path: issue.index.map(|index| Path { section: 1, index }),
    }
}
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Op {
    Get { index: usize },
    Entry { index: usize },
    Validate,
    Bytes,
    Encode,
    Append { bytes: Vec<u8> },
    Free,
}
#[derive(Debug, Serialize)]
struct Read<'a> {
    bytes: Option<&'a [u8]>,
    flags: Option<u16>,
    diagnostics: Vec<Diagnostic>,
}
#[derive(Debug, Serialize)]
struct Entry {
    flags: u16,
    sound: [u8; 8],
    volume: u32,
    pitch: u32,
    offset: u32,
    length: u32,
}
impl Tables {
    pub(super) fn warm(&mut self) -> Result<Vec<u8>, Failure> {
        if self.warmed {
            return Ok(Vec::new());
        }
        // Compile owned and positioned lookup paths once, alongside the core's binary document initialization.
        let mut bytes = b"TLK V1  \0\0\x01\0\0\0\x2c\0\0\0".to_vec();
        let mut entry = [0; tlk::ENTRY];
        entry[0] = 1;
        entry[22] = 1;
        bytes.extend(entry);
        bytes.push(b'A');
        let opened = self.open(&bytes, bytes.len())?;
        let handle = u32::from_le_bytes([opened[0], opened[1], opened[2], opened[3]]);
        self.range(handle, 0, &entry)?;
        self.range(handle, 0, &[])?;
        self.call(handle, br#"{"op":"get","index":0}"#)?;
        self.tables.remove(&handle);
        self.warmed = true;
        Ok(Vec::new())
    }
    pub(super) fn open(&mut self, bytes: &[u8], size: usize) -> Result<Vec<u8>, Failure> {
        if bytes.len() > size {
            return Err(Failure::BadInput("TLK prefix exceeds source size".to_owned()));
        }
        let raw = match Tlk::parse_index(bytes.to_vec(), size) {
            Ok(raw) => raw,
            Err(error) => return refusal(true, error.to_string()),
        };
        let handle = self
            .next
            .checked_add(1)
            .ok_or_else(|| Failure::BadInput("TLK handle space exhausted".to_owned()))?;
        self.next = handle;
        let mut output = handle.to_le_bytes().to_vec();
        output.extend(
            u32::try_from(raw.count())
                .map_err(|e| Failure::BadInput(e.to_string()))?
                .to_le_bytes(),
        );
        output.extend(raw.language_id().to_le_bytes());
        self.tables.insert(handle, raw);
        Ok(output)
    }
    pub(super) fn call(&mut self, handle: u32, input: &[u8]) -> Result<Vec<u8>, Failure> {
        let op: Op = parse(input, "TLK operation")?;
        if matches!(op, Op::Free) {
            self.tables.remove(&handle).ok_or(Failure::BadHandle(handle))?;
            return Ok(Vec::new());
        }
        let table = self.tables.get_mut(&handle).ok_or(Failure::BadHandle(handle))?;
        match op {
            Op::Get { index } => {
                let flags = table.entry(index).map(|e| e.flags);
                match table.read(index) {
                    Ok(bytes) => json(&Read {
                        bytes,
                        flags,
                        diagnostics: Vec::new(),
                    }),
                    Err(tlk::Error::Unreadable(issue)) => json(&Read {
                        bytes: None,
                        flags,
                        diagnostics: vec![diagnostic(issue)],
                    }),
                    Err(error) => Err(Failure::BadInput(error.to_string())),
                }
            }
            Op::Entry { index } => json(&table.entry(index).map(|e| Entry {
                flags: e.flags,
                sound: e.sound,
                volume: e.volume,
                pitch: e.pitch,
                offset: e.offset,
                length: e.length,
            })),
            Op::Validate => json(&table.validate().into_iter().map(diagnostic).collect::<Vec<_>>()),
            Op::Bytes => Ok(table.bytes().to_vec()),
            Op::Encode => table.encode().or_else(|error| refusal(false, error.to_string())),
            Op::Append { bytes } => match table.append(&bytes) {
                Ok(index) => json(&index),
                Err(error) => refusal(false, error.to_string()),
            },
            Op::Free => Err(Failure::BadHandle(handle)),
        }
    }
    pub(super) fn load(&mut self, handle: u32, bytes: &[u8], size: usize) -> Result<Vec<u8>, Failure> {
        let table = self.tables.get_mut(&handle).ok_or(Failure::BadHandle(handle))?;
        let next = Tlk::parse_index(bytes.to_vec(), size).map_err(|e| Failure::BadInput(e.to_string()))?;
        if next.bytes()[..tlk::HEADER] != table.bytes()[..tlk::HEADER] {
            return Err(Failure::BadInput("TLK load must retain the opened header".to_owned()));
        }
        *table = next;
        json(&table.validate().into_iter().map(diagnostic).collect::<Vec<_>>())
    }
    // Range transport: flags u16, state u16 (0 absent, 1 present, 2 fault), offset/length u32, then diagnostics.
    pub(super) fn range(&self, handle: u32, index: usize, entry: &[u8]) -> Result<Vec<u8>, Failure> {
        let table = self.tables.get(&handle).ok_or(Failure::BadHandle(handle))?;
        let flags = if entry.is_empty() {
            table.entry(index)
        } else {
            tlk::read_entry(entry)
        }
        .map_or(0, |e| e.flags);
        let result = if entry.is_empty() {
            table.display_range(index)
        } else {
            table.external_range(index, entry)
        };
        let mut output = flags.to_le_bytes().to_vec();
        match result {
            Ok(range) => {
                output.extend(u16::from(range.is_some()).to_le_bytes());
                let range = range.unwrap_or(0..0);
                output.extend(
                    u32::try_from(range.start)
                        .map_err(|e| Failure::BadInput(e.to_string()))?
                        .to_le_bytes(),
                );
                output.extend(
                    u32::try_from(range.len())
                        .map_err(|e| Failure::BadInput(e.to_string()))?
                        .to_le_bytes(),
                );
            }
            Err(tlk::Error::Unreadable(issue)) => {
                output.extend(2_u16.to_le_bytes());
                output.extend([0; 8]);
                output.extend(json(&vec![diagnostic(issue)])?);
            }
            Err(error) => return Err(Failure::BadInput(error.to_string())),
        }
        Ok(output)
    }
    // Transport records: count u32, then flags u16, readable u16, length u32, raw payload for each row.
    pub(super) fn rows(&self, handle: u32, start: usize, count: usize) -> Result<Vec<u8>, Failure> {
        let table = self.tables.get(&handle).ok_or(Failure::BadHandle(handle))?;
        let available = table.count().min((table.bytes().len() - tlk::HEADER) / tlk::ENTRY);
        let end = start.saturating_add(count.min(2048)).min(available);
        let mut output = u32::try_from(end.saturating_sub(start))
            .unwrap_or(0)
            .to_le_bytes()
            .to_vec();
        for index in start..end {
            let flags = table.entry(index).map_or(0, |e| e.flags);
            let bytes = table.read(index).ok().flatten();
            output.extend(flags.to_le_bytes());
            output.extend(u16::from(bytes.is_some()).to_le_bytes());
            let bytes = bytes.unwrap_or_default();
            output.extend(
                u32::try_from(bytes.len())
                    .map_err(|_| Failure::BadInput("TLK row exceeds transport size".to_owned()))?
                    .to_le_bytes(),
            );
            output.extend(bytes);
        }
        Ok(output)
    }
}
fn refusal<T>(identity: bool, message: String) -> Result<T, Failure> {
    use formats_ie::diagnostic::{Code, Diagnostic, Severity};
    Err(Failure::Refused(vec![Diagnostic {
        severity: Severity::Error,
        code: if identity {
            Code::NotFormat
        } else {
            Code::SectionUnreadable
        },
        path: None,
        message,
    }]))
}
