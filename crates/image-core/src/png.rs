//! PNG default-image decoding and indexed/RGBA PNG and APNG output.
use crate::{ColourModel, Diagnostic, Error, Frame, MAX_ANIMATION_PIXELS, MAX_INFLATED_BYTES, Palette, pixel_count};
use std::ops::Range;

pub const SPEC: &str = include_str!("../spec/png.json");
pub const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub frame: Frame,
    pub model: ColourModel,
    pub palette: Option<Palette>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Png {
    original: Vec<u8>,
    chunks: Vec<([u8; 4], Range<usize>)>,
    pub width: u32,
    pub height: u32,
    pub model: Option<ColourModel>,
    pub diagnostics: Vec<Diagnostic>,
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
/// Standard reflected CRC-32 used by PNG chunks.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320_u32.wrapping_mul(crc & 1));
        }
    }
    !crc
}
impl Png {
    /// Only the signature can refuse an open. No IDAT inflate occurs here.
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        if !original.starts_with(&SIGNATURE) {
            return Err(Error::NotFormat);
        }
        let mut p = Self {
            original,
            chunks: Vec::new(),
            width: 0,
            height: 0,
            model: None,
            diagnostics: Vec::new(),
        };
        let mut cursor = 8_usize;
        let mut ended = false;
        while cursor.checked_add(12).is_some_and(|n| n <= p.original.len()) {
            let size = usize::try_from(word(&p.original, cursor)).map_err(|_| Error::TooLarge)?;
            let Some(end) = cursor
                .checked_add(12)
                .and_then(|v| v.checked_add(size))
                .filter(|&v| v <= p.original.len())
            else {
                p.issue("truncated-chunk", "PNG chunk extends beyond the file");
                break;
            };
            let kind = [
                p.original[cursor + 4],
                p.original[cursor + 5],
                p.original[cursor + 6],
                p.original[cursor + 7],
            ];
            if crc32(&p.original[cursor + 4..end - 4]) != word(&p.original, end - 4) {
                p.issue("chunk-crc", "PNG chunk CRC does not match its data");
            }
            p.chunks.push((kind, cursor + 8..end - 4));
            cursor = end;
            if &kind == b"IEND" {
                ended = true;
                break;
            }
        }
        if !ended {
            p.issue("missing-iend", "PNG has no complete IEND chunk");
        }
        if ended && cursor < p.original.len() {
            p.issue("trailing-bytes", "Bytes follow PNG IEND");
        }
        if let Some((width, height, depth, kind, modes)) = p
            .chunk(b"IHDR")
            .filter(|b| b.len() == 13)
            .map(|b| (word(b, 0), word(b, 4), b[8], b[9], [b[10], b[11], b[12]]))
        {
            p.width = width;
            p.height = height;
            p.model = match (depth, kind, modes) {
                (8, 3, [0, 0, 0]) => Some(ColourModel::Indexed),
                (8, 6, [0, 0, 0]) => Some(ColourModel::Rgba),
                _ => None,
            };
            if p.model.is_none() {
                p.issue(
                    "unsupported-png",
                    "PNG requires non-interlaced 8-bit indexed or RGBA data",
                );
            }
            if p.width == 0 || p.height == 0 || pixel_count(p.width, p.height).is_err() {
                p.issue("allocation-limit", "PNG dimensions exceed the frame limit or are zero");
            }
        } else {
            p.issue("invalid-ihdr", "PNG needs a complete 13-byte IHDR");
        }
        Ok(p)
    }
    fn issue(&mut self, code: &'static str, message: &str) {
        self.diagnostics.push(Diagnostic::new(code, None, message));
    }
    fn chunk(&self, kind: &[u8; 4]) -> Option<&[u8]> {
        self.chunks
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, r)| &self.original[r.clone()])
    }
    pub fn original(&self) -> &[u8] {
        &self.original
    }
    pub fn decode(&self) -> Result<Decoded, Error> {
        let model = self
            .model
            .ok_or_else(|| Error::Unreadable("PNG variant cannot be decoded".into()))?;
        pixel_count(self.width, self.height)?;
        if self.width == 0 || self.height == 0 {
            return Err(Error::Unreadable("PNG dimensions must be positive".into()));
        }
        let stride = model.stride();
        let row = usize::try_from(self.width)
            .map_err(|_| Error::TooLarge)?
            .checked_mul(stride)
            .ok_or(Error::TooLarge)?;
        let height = usize::try_from(self.height).map_err(|_| Error::TooLarge)?;
        let inflated = row
            .checked_add(1)
            .and_then(|r| r.checked_mul(height))
            .filter(|&n| n <= MAX_INFLATED_BYTES)
            .ok_or(Error::TooLarge)?;
        let mut compressed = Vec::new();
        for (_, r) in self.chunks.iter().filter(|(k, _)| k == b"IDAT") {
            compressed.extend(&self.original[r.clone()]);
        }
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&compressed, inflated)
            .map_err(|_| Error::Unreadable("Invalid or oversized PNG zlib stream".into()))?;
        if raw.len() != inflated {
            return Err(Error::Unreadable("PNG scanline byte count differs from IHDR".into()));
        }
        let mut pixels = vec![0; row.checked_mul(height).ok_or(Error::TooLarge)?];
        for y in 0..height {
            let source = &raw[y * (row + 1)..(y + 1) * (row + 1)];
            for x in 0..row {
                let at = y * row + x;
                let a = if x >= stride { pixels[at - stride] } else { 0 };
                let b = if y > 0 { pixels[at - row] } else { 0 };
                let c = if y > 0 && x >= stride {
                    pixels[at - row - stride]
                } else {
                    0
                };
                let prediction = match source[0] {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => u8::try_from((u16::from(a) + u16::from(b)) / 2).map_err(|_| Error::TooLarge)?,
                    4 => paeth(a, b, c),
                    _ => return Err(Error::Unreadable("Invalid PNG scanline filter".into())),
                };
                pixels[at] = source[x + 1].wrapping_add(prediction);
            }
        }
        let palette = if model == ColourModel::Indexed {
            let mut palette = [[0, 0, 0, 255]; 256];
            if let Some(plte) = self.chunk(b"PLTE") {
                for (rgb, c) in plte.as_chunks::<3>().0.iter().take(256).zip(palette.iter_mut()) {
                    c[..3].copy_from_slice(rgb);
                }
            }
            if let Some(trns) = self.chunk(b"tRNS") {
                for (&a, c) in trns.iter().take(256).zip(palette.iter_mut()) {
                    c[3] = a;
                }
            }
            Some(palette)
        } else {
            None
        };
        Ok(Decoded {
            frame: Frame {
                width: self.width,
                height: self.height,
                offset_x: 0,
                offset_y: 0,
                pixels,
            },
            model,
            palette,
        })
    }
}
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (aa, bb, cc) = (i32::from(a), i32::from(b), i32::from(c));
    let p = aa + bb - cc;
    let (pa, pb, pc) = ((p - aa).abs(), (p - bb).abs(), (p - cc).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) -> Result<(), Error> {
    out.extend(u32::try_from(bytes.len()).map_err(|_| Error::TooLarge)?.to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(bytes);
    out.extend(crc32(&out[start..]).to_be_bytes());
    Ok(())
}
fn header(out: &mut Vec<u8>, w: u32, h: u32, model: ColourModel) -> Result<(), Error> {
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, if model == ColourModel::Indexed { 3 } else { 6 }, 0, 0, 0]);
    chunk(out, b"IHDR", &ihdr)
}
fn colours(out: &mut Vec<u8>, model: ColourModel, palette: Option<&Palette>) -> Result<(), Error> {
    if model == ColourModel::Indexed {
        let p = palette.ok_or_else(|| Error::Invalid("Indexed PNG requires a palette".into()))?;
        let mut rgb = Vec::with_capacity(768);
        let mut alpha = Vec::with_capacity(256);
        for c in p {
            rgb.extend(&c[..3]);
            alpha.push(c[3]);
        }
        chunk(out, b"PLTE", &rgb)?;
        if alpha.iter().any(|&a| a != 255) {
            chunk(out, b"tRNS", &alpha)?;
        }
    }
    Ok(())
}
fn deflate(frame: &Frame, model: ColourModel) -> Result<Vec<u8>, Error> {
    frame.validate(model)?;
    if frame.width == 0 || frame.height == 0 {
        return Err(Error::Invalid("PNG dimensions must be positive".into()));
    }
    let row = usize::try_from(frame.width)
        .map_err(|_| Error::TooLarge)?
        .checked_mul(model.stride())
        .ok_or(Error::TooLarge)?;
    let capacity = frame
        .pixels
        .len()
        .checked_add(usize::try_from(frame.height).map_err(|_| Error::TooLarge)?)
        .filter(|&n| n <= MAX_INFLATED_BYTES)
        .ok_or(Error::TooLarge)?;
    let mut raw = Vec::with_capacity(capacity);
    for r in frame.pixels.chunks_exact(row) {
        raw.push(0);
        raw.extend(r);
    }
    Ok(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6))
}
pub fn encode(frame: &Frame, model: ColourModel, palette: Option<&Palette>) -> Result<Vec<u8>, Error> {
    let compressed = deflate(frame, model)?;
    let mut out = SIGNATURE.to_vec();
    header(&mut out, frame.width, frame.height, model)?;
    colours(&mut out, model, palette)?;
    chunk(&mut out, b"IDAT", &compressed)?;
    chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}
/// Centers smaller source frames on the largest canvas with transparent padding.
pub fn encode_apng(
    frames: &[Frame],
    model: ColourModel,
    palette: Option<&Palette>,
    fps: u16,
) -> Result<Vec<u8>, Error> {
    if frames.is_empty() {
        return Err(Error::Invalid("APNG encode: at least one frame is required".into()));
    }
    let width = frames.iter().map(|f| f.width).max().unwrap_or(0);
    let height = frames.iter().map(|f| f.height).max().unwrap_or(0);
    let canvas_pixels = pixel_count(width, height)?;
    let count = u32::try_from(frames.len()).map_err(|_| Error::TooLarge)?;
    let mut total = 0_usize;
    for frame in frames {
        frame.validate(model)?;
        total = total
            .checked_add(canvas_pixels)
            .filter(|&n| n <= MAX_ANIMATION_PIXELS)
            .ok_or(Error::TooLarge)?;
    }
    let mut out = SIGNATURE.to_vec();
    header(&mut out, width, height, model)?;
    let mut actl = count.to_be_bytes().to_vec();
    actl.extend(0_u32.to_be_bytes());
    chunk(&mut out, b"acTL", &actl)?;
    colours(&mut out, model, palette)?;
    let mut sequence = 0_u32;
    for (i, frame) in frames.iter().enumerate() {
        let padded;
        let frame = if frame.width == width && frame.height == height {
            frame
        } else {
            let size = canvas_pixels.checked_mul(model.stride()).ok_or(Error::TooLarge)?;
            let fill = if model == ColourModel::Indexed {
                palette
                    .and_then(|p| p.iter().position(|c| c[3] == 0))
                    .and_then(|i| u8::try_from(i).ok())
                    .unwrap_or(0)
            } else {
                0
            };
            let mut pixels = vec![fill; size];
            let dx = usize::try_from((width - frame.width) / 2).map_err(|_| Error::TooLarge)?;
            let dy = usize::try_from((height - frame.height) / 2).map_err(|_| Error::TooLarge)?;
            let row = usize::try_from(frame.width)
                .map_err(|_| Error::TooLarge)?
                .checked_mul(model.stride())
                .ok_or(Error::TooLarge)?;
            let canvas_row = usize::try_from(width)
                .map_err(|_| Error::TooLarge)?
                .checked_mul(model.stride())
                .ok_or(Error::TooLarge)?;
            if row > 0 {
                for (y, line) in frame.pixels.chunks_exact(row).enumerate() {
                    let start = (y + dy) * canvas_row + dx * model.stride();
                    pixels[start..start + row].copy_from_slice(line);
                }
            }
            padded = Frame {
                width,
                height,
                offset_x: 0,
                offset_y: 0,
                pixels,
            };
            &padded
        };
        let mut fctl = sequence.to_be_bytes().to_vec();
        sequence = sequence.checked_add(1).ok_or(Error::TooLarge)?;
        fctl.extend(frame.width.to_be_bytes());
        fctl.extend(frame.height.to_be_bytes());
        fctl.extend([0; 8]);
        fctl.extend(1_u16.to_be_bytes());
        fctl.extend(if fps == 0 { 10_u16 } else { fps }.to_be_bytes());
        fctl.extend([1, 0]);
        chunk(&mut out, b"fcTL", &fctl)?;
        let compressed = deflate(frame, model)?;
        if i == 0 {
            chunk(&mut out, b"IDAT", &compressed)?;
        } else {
            let mut fdat = sequence.to_be_bytes().to_vec();
            sequence = sequence.checked_add(1).ok_or(Error::TooLarge)?;
            fdat.extend(compressed);
            chunk(&mut out, b"fdAT", &fdat)?;
        }
    }
    chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}
#[cfg(test)]
mod tests {
    #[test]
    fn crc_vector() {
        assert_eq!(super::crc32(b"123456789"), 0xcbf43926);
    }
}
