//! Owned image models, bounded byte codecs and compact frame transport.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const MAX_FRAME_PIXELS: usize = 1 << 24;
pub const MAX_INFLATED_BYTES: usize = 1 << 28;
pub const MAX_ANIMATION_PIXELS: usize = 1 << 26;
pub type Palette = [[u8; 4]; 256];

/// Recoverable source fault. An unreadable frame does not invalidate file identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub frame: Option<usize>,
    pub message: String,
}
impl Diagnostic {
    pub fn new(code: &'static str, frame: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            code,
            frame,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotFormat,
    Unreadable(String),
    Invalid(String),
    TooLarge,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFormat => f.write_str("Bytes do not identify the selected image format"),
            Self::Unreadable(s) | Self::Invalid(s) => f.write_str(s),
            Self::TooLarge => f.write_str("Image exceeds the allocation or wire limit"),
        }
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColourModel {
    Indexed,
    Rgba,
}
impl ColourModel {
    pub const fn stride(self) -> usize {
        match self {
            Self::Indexed => 1,
            Self::Rgba => 4,
        }
    }
}

/// One owned row-major image. Offsets are format-specific stored values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub pixels: Vec<u8>,
}
impl Frame {
    pub fn validate(&self, model: ColourModel) -> Result<usize, Error> {
        let pixels = pixel_count(self.width, self.height)?;
        if pixels.checked_mul(model.stride()) != Some(self.pixels.len()) {
            return Err(Error::Invalid("Pixel payload does not match frame dimensions".into()));
        }
        Ok(pixels)
    }
}
pub fn pixel_count(width: u32, height: u32) -> Result<usize, Error> {
    let n = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .ok_or(Error::TooLarge)?;
    if n > MAX_FRAME_PIXELS {
        return Err(Error::TooLarge);
    }
    Ok(n)
}

/// Shared animation data. The FRM codec validates its six-direction constraints on write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    pub model: ColourModel,
    pub palette: Option<Palette>,
    pub frames: Vec<Frame>,
    /// Ordered frame indices. BAM lookup entries may name a missing frame; consumers
    /// that need pixels must use `frames.get(index)` or `validate_references()`.
    pub sequences: Vec<Vec<usize>>,
    pub fps: u16,
    pub action_frame: u16,
    pub direction_x: [i16; 6],
    pub direction_y: [i16; 6],
}
impl Default for Animation {
    fn default() -> Self {
        Self {
            model: ColourModel::Indexed,
            palette: Some([[0, 0, 0, 255]; 256]),
            frames: Vec::new(),
            sequences: vec![Vec::new(); 6],
            fps: 0,
            action_frame: 0,
            direction_x: [0; 6],
            direction_y: [0; 6],
        }
    }
}
impl Animation {
    pub fn validate(&self) -> Result<(), Error> {
        let mut total = 0_usize;
        for f in &self.frames {
            total = total.checked_add(f.validate(self.model)?).ok_or(Error::TooLarge)?;
            if total > MAX_ANIMATION_PIXELS {
                return Err(Error::TooLarge);
            }
        }
        Ok(())
    }
    /// Require drawable references for formats and operations that cannot carry missing entries.
    pub fn validate_references(&self) -> Result<(), Error> {
        self.validate()?;
        for seq in &self.sequences {
            if seq.iter().any(|&i| i >= self.frames.len()) {
                return Err(Error::Invalid("Frame reference outside frame pool".into()));
            }
        }
        Ok(())
    }
}

pub mod animation_set;
pub mod interchange;
pub mod packet;
pub mod png;
pub mod set_composition;
pub mod set_conversion;
pub mod set_manifest;
