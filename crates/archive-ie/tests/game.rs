//! The namespace over synthetic installs held in memory: precedence, absent archives, tilesets and the compressed
//! BIF shapes. Real installs are compared with the TypeScript index by `binary/test/tools/namespace-compare.ts`.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use archive_ie::{
    Error, FileSystem, Game, Location, Origin,
    bif::{Bif, Shape, TilesetInfo},
};
use miniz_oxide::deflate::compress_to_vec_zlib;

const ITM: u16 = 0x03ed;
const TIS: u16 = 0x03eb;

#[derive(Default)]
struct MemFs {
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl MemFs {
    fn put(&mut self, path: &str, bytes: Vec<u8>) {
        self.files.insert(PathBuf::from(path), bytes);
    }
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, path.display().to_string())
}

impl FileSystem for MemFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files.get(path).cloned().ok_or_else(|| not_found(path))
    }

    fn read_range(&self, path: &Path, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let bytes = self.files.get(path).ok_or_else(|| not_found(path))?;
        let start = usize::try_from(offset).map_err(|_| not_found(path))?;
        bytes
            .get(start..start + len)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, path.display().to_string()))
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<OsString>> {
        let mut names: Vec<OsString> = Vec::new();
        for file in self.files.keys() {
            if let Ok(rest) = file.strip_prefix(path)
                && let Some(first) = rest.components().next()
            {
                let name = first.as_os_str().to_os_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if names.is_empty() && !self.files.keys().any(|f| f.starts_with(path)) {
            return Err(not_found(path));
        }
        Ok(names)
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.keys().any(|f| f.starts_with(path))
    }
}

fn u16le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

fn u32le(v: usize) -> [u8; 4] {
    match u32::try_from(v) {
        Ok(v) => v.to_le_bytes(),
        Err(_) => panic!("{v} does not fit a u32 field"),
    }
}

/// A KEY V1 naming `bifs` and the resources `(resref, type, bif index, file index, tileset index)`.
fn key(bifs: &[&str], resources: &[(&str, u16, usize, usize, usize)]) -> Vec<u8> {
    let bif_offset = 24;
    let names_offset = bif_offset + bifs.len() * 12;
    let names_len: usize = bifs.iter().map(|n| n.len() + 1).sum();
    let res_offset = names_offset + names_len;
    let mut out = Vec::new();
    out.extend_from_slice(b"KEY V1  ");
    out.extend(u32le(bifs.len()));
    out.extend(u32le(resources.len()));
    out.extend(u32le(bif_offset));
    out.extend(u32le(res_offset));
    let mut name_at = names_offset;
    for name in bifs {
        out.extend(u32le(0));
        out.extend(u32le(name_at));
        out.extend(u16le(u16::try_from(name.len() + 1).unwrap_or(u16::MAX)));
        out.extend(u16le(1));
        name_at += name.len() + 1;
    }
    for name in bifs {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
    }
    for &(resref, ty, bif, file, tileset) in resources {
        let mut raw = [0u8; 8];
        raw[..resref.len()].copy_from_slice(resref.as_bytes());
        out.extend_from_slice(&raw);
        out.extend(u16le(ty));
        out.extend(u32le((bif << 20) | (tileset << 14) | file));
    }
    out
}

/// A plain BIFF holding `files` (index, bytes) and `tilesets` (index, tile count, tile size, bytes).
fn biff(files: &[(usize, &[u8])], tilesets: &[(usize, usize, usize, &[u8])]) -> Vec<u8> {
    let table_offset = 20;
    let mut data_at = table_offset + files.len() * 16 + tilesets.len() * 20;
    let mut out = Vec::new();
    out.extend_from_slice(b"BIFFV1  ");
    out.extend(u32le(files.len()));
    out.extend(u32le(tilesets.len()));
    out.extend(u32le(table_offset));
    for &(index, bytes) in files {
        out.extend(u32le(index));
        out.extend(u32le(data_at));
        out.extend(u32le(bytes.len()));
        out.extend(u16le(ITM));
        out.extend(u16le(0));
        data_at += bytes.len();
    }
    for &(index, count, size, bytes) in tilesets {
        out.extend(u32le(index << 14));
        out.extend(u32le(data_at));
        out.extend(u32le(count));
        out.extend(u32le(size));
        out.extend(u16le(TIS));
        out.extend(u16le(0));
        data_at += bytes.len();
    }
    for &(_, bytes) in files {
        out.extend_from_slice(bytes);
    }
    for &(_, _, _, bytes) in tilesets {
        out.extend_from_slice(bytes);
    }
    out
}

/// `BIFCV1.0`: the inner archive split into zlib blocks of `block` bytes.
fn bifc(inner: &[u8], block: usize) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"BIFCV1.0");
    out.extend(u32le(inner.len()));
    for chunk in inner.chunks(block) {
        let packed = compress_to_vec_zlib(chunk, 6);
        out.extend(u32le(chunk.len()));
        out.extend(u32le(packed.len()));
        out.extend_from_slice(&packed);
    }
    out
}

/// `BIF V1.0`: the inner archive as one zlib stream, after a stored file name.
fn bif_whole(inner: &[u8], declared: usize) -> Vec<u8> {
    let packed = compress_to_vec_zlib(inner, 6);
    let name = b"inner.bif\0";
    let mut out = Vec::new();
    out.extend_from_slice(b"BIF V1.0");
    out.extend(u32le(name.len()));
    out.extend_from_slice(name);
    out.extend(u32le(declared));
    out.extend(u32le(packed.len()));
    out.extend_from_slice(&packed);
    out
}

fn open(fs: MemFs) -> Game<MemFs> {
    match Game::open(fs, Path::new("/g")) {
        Ok(game) => game,
        Err(e) => panic!("open: {e}"),
    }
}

fn read(game: &Game<MemFs>, resref: &str, ty: u16) -> Vec<u8> {
    match game.read(resref, ty) {
        Ok(bytes) => bytes,
        Err(e) => panic!("read {resref}: {e}"),
    }
}

#[test]
fn among_key_duplicates_the_last_entry_wins() {
    let mut fs = MemFs::default();
    fs.put(
        "/g/chitin.key",
        key(
            &["data/a.bif", "data/b.bif"],
            &[("SW1H01", ITM, 0, 0, 0), ("SW1H01", ITM, 1, 0, 0)],
        ),
    );
    fs.put("/g/data/a.bif", biff(&[(0, b"first")], &[]));
    fs.put("/g/data/b.bif", biff(&[(0, b"second")], &[]));
    let game = open(fs);
    assert_eq!(read(&game, "sw1h01", ITM), b"second");
    assert_eq!(
        game.list().iter().map(|r| r.origin.clone()).collect::<Vec<_>>(),
        vec![Origin::Bif(1)]
    );
}

#[test]
fn a_loose_override_wins_and_resolves_case_insensitively() {
    let mut fs = MemFs::default();
    fs.put("/g/CHITIN.KEY", key(&["data/a.bif"], &[("SW1H01", ITM, 0, 0, 0)]));
    fs.put("/g/Data/A.BIF", biff(&[(0, b"biffed")], &[]));
    fs.put("/g/Override/Sw1H01.ITM", b"loose".to_vec());
    fs.put("/g/Override/noext", b"ignored".to_vec());
    fs.put("/g/Override/.itm", b"ignored".to_vec());
    let game = open(fs);
    assert_eq!(read(&game, "SW1H01", ITM), b"loose");
    assert_eq!(
        game.locate("sw1h01", ITM),
        Some(Location::File(PathBuf::from("/g/Override/Sw1H01.ITM")))
    );
    assert_eq!(game.list().len(), 1);
}

#[test]
fn a_resource_in_an_absent_bif_cannot_be_read() {
    let mut fs = MemFs::default();
    fs.put(
        "/g/chitin.key",
        key(
            &["data/progtest.bif", "../outside.bif"],
            &[("A", ITM, 0, 0, 0), ("B", ITM, 1, 0, 0)],
        ),
    );
    let game = open(fs);
    assert!(!game.can_read("A", ITM));
    assert_eq!(game.locate("A", ITM), None);
    assert!(matches!(game.read("A", ITM), Err(Error::BifMissing { name }) if name == "data/progtest.bif"));
    assert!(matches!(game.read("B", ITM), Err(Error::BifOutsideGame { .. })));
    assert!(matches!(game.read("C", ITM), Err(Error::NotFound { .. })));
}

#[test]
fn a_tileset_is_read_through_the_tileset_index() {
    let mut fs = MemFs::default();
    fs.put("/g/chitin.key", key(&["data/a.bif"], &[("AR0100", TIS, 0, 0, 1)]));
    fs.put("/g/data/a.bif", biff(&[(0, b"file zero")], &[(1, 2, 3, b"tilesX")]));
    let game = open(fs);
    assert_eq!(read(&game, "AR0100", TIS), b"tilesX");
    assert!(matches!(
        game.locate("AR0100", TIS),
        Some(Location::Bif {
            entry: 1,
            tileset: true,
            ..
        })
    ));
}

#[test]
fn tileset_metadata_preserves_count_and_size_in_all_archive_shapes() {
    let inner = biff(
        &[(0, b"file zero")],
        &[(1, 2, 3, b"abcdef"), (7, 3, 2, b"uvwxyz"), (3, 0, 512, b"")],
    );
    for bytes in [inner.clone(), bifc(&inner, 64), bif_whole(&inner, inner.len())] {
        let mut fs = MemFs::default();
        fs.put("/g/a.bif", bytes);
        let path = Path::new("/g/a.bif");
        let bif = Bif::open(&fs, path).unwrap();
        assert_eq!(
            bif.tileset_info(1),
            Some(TilesetInfo {
                tile_count: 2,
                tile_size: 3
            })
        );
        assert_eq!(
            bif.tileset_info(7),
            Some(TilesetInfo {
                tile_count: 3,
                tile_size: 2
            })
        );
        assert_eq!(
            bif.tileset_info(3),
            Some(TilesetInfo {
                tile_count: 0,
                tile_size: 512
            })
        );
        assert_eq!(bif.tileset_info(0), None);
        assert_eq!(bif.read_tileset(&fs, path, 1).unwrap(), b"abcdef");
        assert_eq!(bif.read_tileset(&fs, path, 7).unwrap(), b"uvwxyz");
        assert!(bif.read_tileset(&fs, path, 3).unwrap().is_empty());
        assert_eq!(bif.read_file(&fs, path, 0).unwrap(), b"file zero");
    }
}

#[test]
fn both_compressed_shapes_read_as_the_plain_archive() {
    let payload: Vec<u8> = (0..5000u32).flat_map(u32::to_le_bytes).collect();
    let inner = biff(&[(0, &payload), (3, b"three")], &[]);
    let mut fs = MemFs::default();
    fs.put(
        "/g/chitin.key",
        key(
            &["data/c.bif", "data/w.bif"],
            &[("BIG", ITM, 0, 0, 0), ("THREE", ITM, 0, 3, 0), ("WHOLE", ITM, 1, 3, 0)],
        ),
    );
    fs.put("/g/data/c.bif", bifc(&inner, 4096));
    fs.put("/g/data/w.bif", bif_whole(&inner, inner.len()));
    let game = open(fs);
    assert_eq!(read(&game, "BIG", ITM), payload);
    assert_eq!(read(&game, "THREE", ITM), b"three");
    assert_eq!(read(&game, "WHOLE", ITM), b"three");
    let shapes = [0, 1].map(|i| game.archive(i).map(archive_ie::bif::Bif::shape).ok());
    assert_eq!(shapes, [Some(Shape::Blocks), Some(Shape::Whole)]);
}

#[test]
fn a_stream_shorter_than_declared_is_refused() {
    let inner = biff(&[(0, b"x")], &[]);
    let mut fs = MemFs::default();
    fs.put("/g/chitin.key", key(&["data/w.bif"], &[("X", ITM, 0, 0, 0)]));
    fs.put("/g/data/w.bif", bif_whole(&inner, inner.len() + 1));
    let game = open(fs);
    assert!(
        matches!(game.read("X", ITM), Err(Error::Bif { reason, .. }) if reason.contains("not all of the")),
        "a short stream must be refused"
    );
}
