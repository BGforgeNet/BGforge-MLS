//! Windows BMP bytes as an owned, reusable RGBA primitive.
use crate::bytes::{offset, range, u16_at, u32_at};
use image_core::{ColourModel, Diagnostic, Error, Frame, Palette, pixel_count};

pub const SPEC: &str = include_str!("../spec/bmp.json");
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bmp {
    original: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub palette: Option<Palette>,
    pub palette_len: usize,
    pub diagnostics: Vec<Diagnostic>,
    layout: Option<Layout>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Layout {
    pixel_at: usize,
    stride: usize,
    top_down: bool,
    depth: u16,
    masks: Option<[u32; 4]>,
}
impl Bmp {
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        if !original.starts_with(b"BM") {
            return Err(Error::NotFormat);
        }
        let mut d = Self {
            original,
            width: 0,
            height: 0,
            palette: None,
            palette_len: 0,
            diagnostics: Vec::new(),
            layout: None,
        };
        if let Err(e) = d.read_header() {
            d.diagnostics.push(Diagnostic::new(
                if d.original.len() < 54 {
                    "truncated-header"
                } else {
                    "bitmap-data"
                },
                None,
                e.to_string(),
            ));
        }
        Ok(d)
    }
    fn read_header(&mut self) -> Result<(), Error> {
        let b = &self.original;
        if b.len() < 54 {
            return Err(Error::Unreadable("BMP header is truncated".into()));
        }
        let header = offset(b, 14)?;
        if header < 40 || !range(b, 14, header) {
            return Err(Error::Unreadable("BMP DIB header is unsupported or truncated".into()));
        }
        let width = i32::from_le_bytes([b[18], b[19], b[20], b[21]]);
        let signed_height = i32::from_le_bytes([b[22], b[23], b[24], b[25]]);
        if width <= 0 || signed_height == 0 {
            return Err(Error::Unreadable("BMP dimensions must be positive".into()));
        }
        self.width = u32::try_from(width).map_err(|_| Error::TooLarge)?;
        self.height = signed_height.unsigned_abs();
        pixel_count(self.width, self.height)?;
        let depth = u16_at(b, 28);
        let compression = u32_at(b, 30);
        if ![4, 8, 24, 32].contains(&depth) || (compression != 0 && !(compression == 3 && depth == 32)) {
            return Err(Error::Unreadable("BMP depth or compression is unsupported".into()));
        }
        if depth <= 8 {
            let full = 1_usize << depth;
            let declared = offset(b, 46)?;
            let count = if declared == 0 { full } else { declared.min(full) };
            let start = 14 + header;
            let mut palette = [[0; 4]; 256];
            for (i, color) in palette.iter_mut().enumerate().take(count) {
                let Some(at) = start.checked_add(i * 4).filter(|&p| range(b, p, 3)) else {
                    break;
                };
                *color = [b[at + 2], b[at + 1], b[at], 255];
            }
            self.palette = Some(palette);
            self.palette_len = full;
        }
        let masks = if compression == 3 {
            if !range(b, 54, if header >= 56 { 16 } else { 12 }) {
                return Err(Error::Unreadable("BMP channel masks are truncated".into()));
            }
            Some([
                u32_at(b, 54),
                u32_at(b, 58),
                u32_at(b, 62),
                if header >= 56 { u32_at(b, 66) } else { 0 },
            ])
        } else {
            None
        };
        let pixel_at = offset(b, 10)?;
        let stride = usize::try_from(self.width)
            .map_err(|_| Error::TooLarge)?
            .checked_mul(usize::from(depth))
            .and_then(|n| n.checked_add(31))
            .map(|n| n / 32 * 4)
            .ok_or(Error::TooLarge)?;
        let size = stride
            .checked_mul(usize::try_from(self.height).map_err(|_| Error::TooLarge)?)
            .ok_or(Error::TooLarge)?;
        if !range(b, pixel_at, size) {
            return Err(Error::Unreadable("BMP pixel data runs past EOF".into()));
        }
        self.layout = Some(Layout {
            pixel_at,
            stride,
            top_down: signed_height < 0,
            depth,
            masks,
        });
        Ok(())
    }
    pub fn unchanged_bytes(&self) -> &[u8] {
        &self.original
    }
    pub fn readable(&self) -> bool {
        self.layout.is_some()
    }
    pub fn decode(&self) -> Result<Frame, Error> {
        let layout = self
            .layout
            .as_ref()
            .ok_or_else(|| Error::Unreadable("BMP pixels are unreadable".into()))?;
        let count = pixel_count(self.width, self.height)?;
        let width = usize::try_from(self.width).map_err(|_| Error::TooLarge)?;
        let height = usize::try_from(self.height).map_err(|_| Error::TooLarge)?;
        let mut pixels = vec![0; count.checked_mul(4).ok_or(Error::TooLarge)?];
        for y in 0..height {
            let row = if layout.top_down { y } else { height - 1 - y };
            let row_at = layout.pixel_at + row * layout.stride;
            for x in 0..width {
                let color = if let Some(palette) = &self.palette {
                    let packed = self.original[row_at + if layout.depth == 8 { x } else { x / 2 }];
                    let index = if layout.depth == 8 {
                        packed
                    } else if x % 2 == 0 {
                        packed >> 4
                    } else {
                        packed & 15
                    };
                    palette[usize::from(index)]
                } else if let Some(masks) = layout.masks {
                    let raw = u32_at(&self.original, row_at + x * 4);
                    masks.map(|mask| channel(raw, mask))
                } else {
                    let at = row_at + x * if layout.depth == 24 { 3 } else { 4 };
                    [self.original[at + 2], self.original[at + 1], self.original[at], 255]
                };
                pixels[(y * width + x) * 4..(y * width + x + 1) * 4].copy_from_slice(&color);
            }
        }
        Ok(Frame {
            width: self.width,
            height: self.height,
            offset_x: 0,
            offset_y: 0,
            pixels,
        })
    }
}
fn channel(raw: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 255;
    }
    let shift = mask.trailing_zeros();
    let span = u64::from(mask >> shift);
    let value = u64::from((raw & mask) >> shift);
    u8::try_from((value * 255 + span / 2) / span).unwrap_or(255)
}
pub fn encode(frame: &Frame) -> Result<Vec<u8>, Error> {
    frame.validate(ColourModel::Rgba)?;
    let width = i32::try_from(frame.width).map_err(|_| Error::TooLarge)?;
    let height = i32::try_from(frame.height).map_err(|_| Error::TooLarge)?;
    if width == 0 || height == 0 {
        return Err(Error::Invalid("BMP requires nonzero dimensions".into()));
    }
    let size = u32::try_from(frame.pixels.len()).map_err(|_| Error::TooLarge)?;
    let mut out = b"BM".to_vec();
    out.extend(size.checked_add(70).ok_or(Error::TooLarge)?.to_le_bytes());
    out.extend([0; 4]);
    out.extend(70_u32.to_le_bytes());
    out.extend(56_u32.to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend((-height).to_le_bytes());
    out.extend(1_u16.to_le_bytes());
    out.extend(32_u16.to_le_bytes());
    out.extend(3_u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend([0; 16]);
    for mask in [0x0000_00ff_u32, 0x0000_ff00, 0x00ff_0000, 0xff00_0000] {
        out.extend(mask.to_le_bytes());
    }
    out.extend(&frame.pixels);
    Ok(out)
}
