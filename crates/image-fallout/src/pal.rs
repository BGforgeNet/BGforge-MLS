//! Fallout VGA palette tables and whole-file preservation.
use image_core::{Diagnostic, Error, Palette};

pub const SPEC: &str = include_str!("../spec/pal.json");
/// Canonical Fallout VGA table; whole game PAL files can have additional lookup tables.
pub const DEFAULT_BYTES: &[u8; 768] = include_bytes!("../data/color.pal");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pal {
    original: Vec<u8>,
    palette: Option<Palette>,
    edited: bool,
    pub diagnostics: Vec<Diagnostic>,
}
impl Pal {
    /// An explicit hint allows a damaged short table to open. No pixel data is allocated.
    pub fn open(original: Vec<u8>, hint: bool) -> Result<Self, Error> {
        if original.len() < 768 && !hint {
            return Err(Error::NotFormat);
        }
        let mut diagnostics = Vec::new();
        let palette = if original.len() >= 768 {
            let mut p = [[0, 0, 0, 255]; 256];
            for (rgb, colour) in original[..768].as_chunks::<3>().0.iter().zip(p.iter_mut()) {
                for (v, out) in rgb.iter().zip(colour.iter_mut()) {
                    *out = v.wrapping_shl(2) | (v >> 4);
                }
            }
            Some(p)
        } else {
            diagnostics.push(Diagnostic::new(
                "truncated-palette",
                None,
                "PAL needs 768 bytes for its RGB table",
            ));
            None
        };
        Ok(Self {
            original,
            palette,
            edited: false,
            diagnostics,
        })
    }
    pub fn palette(&self) -> Option<&Palette> {
        self.palette.as_ref()
    }
    pub fn original(&self) -> &[u8] {
        &self.original
    }
    pub fn replace(&mut self, palette: Palette) {
        self.palette = Some(palette);
        self.edited = true;
    }
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if !self.edited {
            return Ok(self.original.clone());
        }
        let p = self
            .palette
            .as_ref()
            .ok_or_else(|| Error::Invalid("PAL has no complete palette".into()))?;
        let mut out = self.original.clone();
        if out.len() < 768 {
            out.resize(768, 0);
        }
        out[..768].copy_from_slice(&projection(p));
        Ok(out)
    }
}
/// A table projection is distinct from a whole document with trailing lookup tables.
pub fn projection(palette: &Palette) -> [u8; 768] {
    let mut bytes = [0; 768];
    for (rgb, colour) in bytes.as_chunks_mut::<3>().0.iter_mut().zip(palette) {
        for (out, value) in rgb.iter_mut().zip(colour) {
            *out = value >> 2;
        }
    }
    bytes
}
