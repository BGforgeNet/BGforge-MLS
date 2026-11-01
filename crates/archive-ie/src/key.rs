//! KEY V1 (`chitin.key`): the BIF table and the resource table, each resource mapped to a BIF and an index in it.

use crate::Error;

const HEADER: usize = 24;
const BIF_ENTRY: usize = 12;
const RES_ENTRY: usize = 14;

/// One BIF the KEY names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BifEntry {
    /// Path relative to a data folder, separators normalized to `/`.
    pub name: String,
    /// Declared archive size.
    pub file_length: u32,
    /// Which install locations hold it (the engine's CD flags).
    pub location_flags: u16,
    /// The name's bytes as stored, terminator and separators included, which an encode writes back.
    pub raw_name: Vec<u8>,
}

/// One resource entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyResource {
    /// Upper-cased, NUL-trimmed name; the engine compares names case-insensitively.
    pub resref: String,
    /// Resource type.
    pub ty: u16,
    /// Index into [`Key::bifs`].
    pub bif_index: usize,
    /// Index in the BIF's tileset table (TIS only).
    pub tileset_index: u32,
    /// Index in the BIF's file table.
    pub file_index: u32,
    /// The 14-byte entry as stored, which an encode writes back.
    pub raw: [u8; RES_ENTRY],
}

/// A parsed `chitin.key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The signature and version as stored.
    pub preamble: [u8; 8],
    /// The BIF table, in file order.
    pub bifs: Vec<BifEntry>,
    /// The resource table, in file order. Where one (resref, type) appears more than once, the last entry wins, as
    /// WeiDU and Near Infinity resolve it.
    pub resources: Vec<KeyResource>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Bytes as Latin-1 characters, the way the TypeScript reader maps each byte to one code point.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The region `[at, at + len)` of a file of `size` bytes, or the refusal naming it.
fn region(size: usize, at: usize, len: usize, what: &str) -> Result<(), Error> {
    match at.checked_add(len) {
        Some(end) if end <= size => Ok(()),
        _ => Err(Error::Key {
            reason: format!("{what} region at {at} of {len} bytes exceeds file size {size}"),
        }),
    }
}

/// Parses a whole KEY file.
///
/// # Errors
/// [`Error::Key`] when the signature is not `KEY V1` or a table runs past the end of the file.
pub fn parse(bytes: &[u8]) -> Result<Key, Error> {
    region(bytes.len(), 0, HEADER, "header")?;
    if &bytes[0..4] != b"KEY " || &bytes[4..6] != b"V1" {
        return Err(Error::Key {
            reason: format!(
                "not a KEY V1 file (signature {:?} version {:?})",
                latin1(&bytes[0..4]),
                latin1(&bytes[4..8])
            ),
        });
    }
    let count = |at| u32_at(bytes, at) as usize;
    let (bif_count, res_count, bif_offset, res_offset) = (count(8), count(12), count(16), count(20));

    let table_len = |n: usize, width: usize| n.saturating_mul(width);
    region(bytes.len(), bif_offset, table_len(bif_count, BIF_ENTRY), "BIF entries")?;
    let mut bifs = Vec::with_capacity(bif_count);
    for i in 0..bif_count {
        let at = bif_offset + i * BIF_ENTRY;
        let name_offset = u32_at(bytes, at + 4) as usize;
        let name_length = usize::from(u16_at(bytes, at + 8));
        region(bytes.len(), name_offset, name_length, &format!("BIF {i} name"))?;
        let stored = &bytes[name_offset..name_offset + name_length];
        let raw = stored.iter().position(|&b| b == 0).map_or(stored, |nul| &stored[..nul]);
        bifs.push(BifEntry {
            name: latin1(raw).replace('\\', "/"),
            file_length: u32_at(bytes, at),
            location_flags: u16_at(bytes, at + 10),
            raw_name: stored.to_vec(),
        });
    }

    region(
        bytes.len(),
        res_offset,
        table_len(res_count, RES_ENTRY),
        "resource entries",
    )?;
    let mut resources = Vec::with_capacity(res_count);
    for i in 0..res_count {
        let at = res_offset + i * RES_ENTRY;
        let name = &bytes[at..at + 8];
        let name = name.iter().position(|&b| b == 0).map_or(name, |nul| &name[..nul]);
        let locator = u32_at(bytes, at + 10);
        let mut raw = [0; RES_ENTRY];
        raw.copy_from_slice(&bytes[at..at + RES_ENTRY]);
        resources.push(KeyResource {
            resref: latin1(name).to_uppercase(),
            ty: u16_at(bytes, at + 8),
            bif_index: ((locator >> 20) & 0xfff) as usize,
            tileset_index: (locator >> 14) & 0x3f,
            file_index: locator & 0x3fff,
            raw,
        });
    }
    let mut preamble = [0; 8];
    preamble.copy_from_slice(&bytes[..8]);
    Ok(Key {
        preamble,
        bifs,
        resources,
    })
}

impl Key {
    /// Removes every resource entry named `resref` (case-insensitively) of type `ty`; returns how many went.
    pub fn remove(&mut self, resref: &str, ty: u16) -> usize {
        let wanted = resref.to_uppercase();
        let before = self.resources.len();
        self.resources.retain(|r| !(r.ty == ty && r.resref == wanted));
        before - self.resources.len()
    }

    /// Encodes the KEY packed, as WeiDU writes one: the header, the BIF entries, every BIF name as stored right
    /// after them, then the resource table with no padding before it.
    ///
    /// # Errors
    /// [`Error::Key`] when a count, offset or name length no longer fits its field.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let too_large = |what: &str| Error::Key {
            reason: format!("{what} does not fit its field"),
        };
        let u32_of = |n: usize, what: &str| u32::try_from(n).map_err(|_| too_large(what));
        let names_at = HEADER + self.bifs.len() * BIF_ENTRY;
        let names_len: usize = self.bifs.iter().map(|b| b.raw_name.len()).sum();
        let res_at = names_at + names_len;
        let mut out = Vec::with_capacity(res_at + self.resources.len() * RES_ENTRY);
        out.extend_from_slice(&self.preamble);
        for n in [self.bifs.len(), self.resources.len(), HEADER, res_at] {
            out.extend(u32_of(n, "a header count or offset")?.to_le_bytes());
        }
        let mut name_at = names_at;
        for bif in &self.bifs {
            out.extend(bif.file_length.to_le_bytes());
            out.extend(u32_of(name_at, "a BIF name offset")?.to_le_bytes());
            let len = u16::try_from(bif.raw_name.len()).map_err(|_| too_large("a BIF name length"))?;
            out.extend(len.to_le_bytes());
            out.extend(bif.location_flags.to_le_bytes());
            name_at += bif.raw_name.len();
        }
        for bif in &self.bifs {
            out.extend_from_slice(&bif.raw_name);
        }
        for resource in &self.resources {
            out.extend_from_slice(&resource.raw);
        }
        Ok(out)
    }
}
