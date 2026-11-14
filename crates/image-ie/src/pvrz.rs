//! PVRZ documents retain their original wrapper independently of readable pixels.
use crate::{
    bc::{self, Format},
    bytes::{range, u32_at},
};
use image_core::{Diagnostic, Error, MAX_INFLATED_BYTES, pixel_count};

pub const SPEC: &str = include_str!("../spec/pvrz.json");
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub format: Format,
    pub rgba: Vec<u8>,
}
#[derive(Debug)]
pub struct Pvrz {
    original: Vec<u8>,
    payload: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub format: Option<Format>,
    data: usize,
    pub diagnostics: Vec<Diagnostic>,
}
impl Pvrz {
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        let mut d = Self {
            original,
            payload: Vec::new(),
            width: 0,
            height: 0,
            format: None,
            data: 0,
            diagnostics: Vec::new(),
        };
        match d.read() {
            Err(Error::NotFormat) => return Err(Error::NotFormat),
            Err(e) => d.diagnostics.push(Diagnostic::new("pvrz-data", None, e.to_string())),
            Ok(()) => (),
        }
        Ok(d)
    }
    fn read(&mut self) -> Result<(), Error> {
        if self.original.len() < 4 {
            return Err(Error::Unreadable("PVRZ length prefix is truncated".into()));
        }
        let declared = u32_at(&self.original, 0) as usize;
        if declared > MAX_INFLATED_BYTES {
            return Err(Error::TooLarge);
        }
        self.payload = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&self.original[4..], MAX_INFLATED_BYTES)
            .map_err(|e| Error::Unreadable(format!("PVRZ inflate failed: {e:?}")))?;
        let b = &self.payload;
        if b.len() >= 4 && !b.starts_with(b"PVR\x03") {
            return Err(Error::NotFormat);
        }
        if b.len() != declared {
            self.diagnostics.push(Diagnostic::new(
                "pvrz-length",
                None,
                "PVRZ inflated length differs from its prefix",
            ));
        }
        if b.len() < 52 {
            return Err(Error::Unreadable("PVR header is truncated".into()));
        }
        self.height = u32_at(b, 24);
        self.width = u32_at(b, 28);
        pixel_count(self.width, self.height)?;
        if self.width == 0 || self.height == 0 {
            return Err(Error::Unreadable("PVR dimensions must be positive".into()));
        }
        self.format = match (u32_at(b, 8), u32_at(b, 12)) {
            (7, 0) => Some(Format::Bc1),
            (11, 0) => Some(Format::Bc3),
            _ => None,
        };
        let format = self
            .format
            .ok_or_else(|| Error::Unreadable("PVR pixel format is unsupported".into()))?;
        if [32, 36, 40, 44].into_iter().any(|at| u32_at(b, at) != 1) {
            self.diagnostics.push(Diagnostic::new(
                "pvr-surfaces",
                None,
                "PVR has unsupported depth, surfaces, faces or mip levels; only the first texture is decoded",
            ));
        }
        self.data = 52_usize.checked_add(u32_at(b, 48) as usize).ok_or(Error::TooLarge)?;
        let needed = self.width.div_ceil(4) as usize * self.height.div_ceil(4) as usize * format.block_bytes();
        if !range(b, self.data, needed) {
            return Err(Error::Unreadable("PVR texture data is truncated".into()));
        }
        Ok(())
    }
    pub fn bytes(&self) -> &[u8] {
        &self.original
    }
    pub fn decode(&self) -> Result<Texture, Error> {
        let format = self
            .format
            .ok_or_else(|| Error::Unreadable("PVR pixels are unreadable".into()))?;
        let blocks = self
            .payload
            .get(self.data..)
            .ok_or_else(|| Error::Unreadable("PVR blocks are unreadable".into()))?;
        Ok(Texture {
            width: self.width,
            height: self.height,
            format,
            rgba: bc::decode(blocks, self.width, self.height, format)?,
        })
    }
}
pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let blocks = bc::encode_bc3(rgba, width, height)?;
    let mut payload = vec![0; 52];
    payload[..4].copy_from_slice(b"PVR\x03");
    for (at, n) in [
        (8, 11_u32),
        (24, height),
        (28, width),
        (32, 1),
        (36, 1),
        (40, 1),
        (44, 1),
    ] {
        payload[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    payload.extend(blocks);
    let mut out = u32::try_from(payload.len())
        .map_err(|_| Error::TooLarge)?
        .to_le_bytes()
        .to_vec();
    out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&payload, 6));
    Ok(out)
}
