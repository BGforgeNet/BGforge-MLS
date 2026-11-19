//! BIF archives. Three on-disk shapes, told apart by the signature: `BIFFV1` (plain, read by position), `BIF V1.0`
//! (the inner BIFF as one zlib stream) and `BIFCV1.0` (the inner BIFF as separately compressed blocks). The
//! compressed shapes have no random access, so they inflate once into memory.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{Error, FileSystem};

const HEADER: usize = 20;
const FILE_ENTRY: usize = 16;
const TILESET_ENTRY: usize = 20;

/// Deflate's best case: one length/distance pair reproduces at most 258 bytes and costs at least about 2 bits, so
/// a byte of input yields at most 1032 bytes. A larger claim is a corrupt or hostile stream, refused before it
/// allocates.
const MAX_INFLATE_RATIO: usize = 1032;

/// Which on-disk shape an archive has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `BIFFV1`.
    Plain,
    /// `BIF V1.0`: one zlib stream.
    Whole,
    /// `BIFCV1.0`: zlib blocks.
    Blocks,
}

/// The geometry stored in one BIF tileset table entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilesetInfo {
    /// Number of tiles in the entry.
    pub tile_count: u32,
    /// Size of one tile in bytes.
    pub tile_size: u32,
}

#[derive(Debug)]
struct TilesetEntry {
    offset: u64,
    len: usize,
    info: TilesetInfo,
}

#[derive(Debug)]
enum Body {
    Plain(PathBuf),
    Inflated(Vec<u8>),
}

/// An open archive: its tables, and either its path (plain) or its inflated bytes (compressed).
#[derive(Debug)]
pub struct Bif {
    shape: Shape,
    body: Body,
    files: HashMap<u32, (u64, usize)>,
    tilesets: HashMap<u32, TilesetEntry>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn malformed(path: &Path, reason: String) -> Error {
    Error::Bif {
        path: path.to_path_buf(),
        reason,
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    |source| Error::Io { path, source }
}

fn inflate(path: &Path, compressed: &[u8]) -> Result<Vec<u8>, Error> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
        compressed,
        compressed.len().saturating_mul(MAX_INFLATE_RATIO),
    )
    .map_err(|e| malformed(path, format!("zlib stream does not inflate: {:?}", e.status)))
}

fn checked_len(path: &Path, inflated: Vec<u8>, declared: usize) -> Result<Vec<u8>, Error> {
    if inflated.len() == declared {
        Ok(inflated)
    } else {
        Err(malformed(
            path,
            format!(
                "stream inflates to {} bytes, not all of the {declared} it declares",
                inflated.len()
            ),
        ))
    }
}

/// `BIF V1.0`: signature, version, filename length, filename, uncompressed length, compressed length, one stream.
fn inflate_whole(path: &Path, all: &[u8]) -> Result<Vec<u8>, Error> {
    if all.len() < 12 {
        return Err(malformed(path, "BIF V1.0 header is truncated".into()));
    }
    let name_len = u32_at(all, 8) as usize;
    let stream_start = 12usize.saturating_add(name_len).saturating_add(8);
    if stream_start > all.len() {
        return Err(malformed(
            path,
            format!("BIF V1.0 header claims a filename of {name_len} bytes, past the end of the file"),
        ));
    }
    let declared = u32_at(all, 12 + name_len) as usize;
    checked_len(path, inflate(path, &all[stream_start..])?, declared)
}

/// `BIFCV1.0`: signature, version, uncompressed size, then blocks of (inflated size, compressed size, stream).
/// The declared total bounds the loop, never an allocation: it comes off the file.
fn inflate_blocks(path: &Path, all: &[u8]) -> Result<Vec<u8>, Error> {
    if all.len() < 12 {
        return Err(malformed(path, "BIFC header is truncated".into()));
    }
    let total = u32_at(all, 8) as usize;
    let mut out = Vec::new();
    let mut pos = 12;
    while pos + 8 <= all.len() && out.len() < total {
        let compressed = u32_at(all, pos + 4) as usize;
        pos += 8;
        let Some(end) = pos.checked_add(compressed).filter(|&end| end <= all.len()) else {
            return Err(malformed(
                path,
                format!(
                    "BIFC block at {} claims {compressed} bytes and runs past the end of the file",
                    pos - 8
                ),
            ));
        };
        out.extend_from_slice(&inflate(path, &all[pos..end])?);
        pos = end;
    }
    checked_len(path, out, total)
}

impl Bif {
    /// Opens an archive, inflating the compressed shapes.
    ///
    /// # Errors
    /// [`Error::Io`] on a read failure; [`Error::Bif`] on an unknown signature, a stream that does not inflate to
    /// its declared size, or a table past the end of the archive.
    pub fn open(fs: &(impl FileSystem + ?Sized), path: &Path) -> Result<Self, Error> {
        let signature = fs.read_range(path, 0, 8).map_err(io(path))?;
        let (shape, body) = match &signature[..4] {
            b"BIFF" => (Shape::Plain, Body::Plain(path.to_path_buf())),
            b"BIF " => (
                Shape::Whole,
                Body::Inflated(inflate_whole(path, &fs.read(path).map_err(io(path))?)?),
            ),
            b"BIFC" => (
                Shape::Blocks,
                Body::Inflated(inflate_blocks(path, &fs.read(path).map_err(io(path))?)?),
            ),
            other => {
                let shown: String = other.iter().map(|&b| char::from(b)).collect();
                return Err(malformed(path, format!("unrecognized BIF signature {shown:?}")));
            }
        };
        let mut bif = Self {
            shape,
            body,
            files: HashMap::new(),
            tilesets: HashMap::new(),
        };
        let head = bif.range(fs, path, 0, HEADER)?;
        if &head[..4] != b"BIFF" {
            return Err(malformed(path, "the inner archive is not BIFF V1".into()));
        }
        let file_count = u32_at(&head, 8) as usize;
        let tileset_count = u32_at(&head, 12) as usize;
        let table_len = file_count
            .saturating_mul(FILE_ENTRY)
            .saturating_add(tileset_count.saturating_mul(TILESET_ENTRY));
        let table = bif.range(fs, path, u64::from(u32_at(&head, 16)), table_len)?;
        for i in 0..file_count {
            let at = i * FILE_ENTRY;
            let index = u32_at(&table, at) & 0x3fff;
            let entry = (u64::from(u32_at(&table, at + 4)), u32_at(&table, at + 8) as usize);
            bif.files.insert(index, entry);
        }
        for i in 0..tileset_count {
            let at = file_count * FILE_ENTRY + i * TILESET_ENTRY;
            let index = (u32_at(&table, at) >> 14) & 0x3f;
            let info = TilesetInfo {
                tile_count: u32_at(&table, at + 8),
                tile_size: u32_at(&table, at + 12),
            };
            let len = (info.tile_count as usize).saturating_mul(info.tile_size as usize);
            bif.tilesets.insert(
                index,
                TilesetEntry {
                    offset: u64::from(u32_at(&table, at + 4)),
                    len,
                    info,
                },
            );
        }
        Ok(bif)
    }

    /// The archive's on-disk shape.
    #[must_use]
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// Stored tile count and bytes per tile at the decoded tileset `index`, as used by [`Self::read_tileset`].
    /// Returns `None` when the entry is absent. Reads only table metadata, without reading or validating its payload.
    #[must_use]
    pub fn tileset_info(&self, index: u32) -> Option<TilesetInfo> {
        self.tilesets.get(&index).map(|entry| entry.info)
    }

    fn range(&self, fs: &(impl FileSystem + ?Sized), path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        match &self.body {
            Body::Plain(file) => fs.read_range(file, offset, len).map_err(io(file)),
            Body::Inflated(bytes) => usize::try_from(offset)
                .ok()
                .and_then(|start| bytes.get(start..start.checked_add(len)?))
                .map(<[u8]>::to_vec)
                .ok_or_else(|| malformed(path, format!("region at {offset} of {len} bytes is past the end"))),
        }
    }

    /// The non-tileset resource at `index`.
    ///
    /// # Errors
    /// [`Error::Bif`] when the archive has no such entry or its data lies past the end; [`Error::Io`] on a read
    /// failure.
    pub fn read_file(&self, fs: &(impl FileSystem + ?Sized), path: &Path, index: u32) -> Result<Vec<u8>, Error> {
        let &(offset, len) = self
            .files
            .get(&index)
            .ok_or_else(|| malformed(path, format!("no file index {index} in BIF")))?;
        self.range(fs, path, offset, len)
    }

    /// The tileset resource at `index` (tile count times tile size bytes).
    ///
    /// # Errors
    /// As [`Self::read_file`].
    pub fn read_tileset(&self, fs: &(impl FileSystem + ?Sized), path: &Path, index: u32) -> Result<Vec<u8>, Error> {
        let entry = self
            .tilesets
            .get(&index)
            .ok_or_else(|| malformed(path, format!("no tileset index {index} in BIF")))?;
        self.range(fs, path, entry.offset, entry.len)
    }
}
