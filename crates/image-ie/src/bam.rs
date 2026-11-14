//! Table-only BAM v1 documents with selected raw and RLE frame decoding.
use crate::bytes::{i16_at, offset, range, u16_at, u32_at};
use image_core::{
    Animation, ColourModel, Diagnostic, Error, Frame, MAX_ANIMATION_PIXELS, MAX_INFLATED_BYTES, Palette, pixel_count,
};

pub const SPEC: &str = include_str!("../spec/bam-v1.json");
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTable {
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub start: usize,
    pub rle: bool,
    pub readable: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bam {
    original: Vec<u8>,
    inner: Option<Vec<u8>>,
    compressed: bool,
    pub palette: Palette,
    pub transparent: u8,
    pub frames: Vec<FrameTable>,
    pub sequences: Vec<Vec<usize>>,
    pub diagnostics: Vec<Diagnostic>,
}
impl Bam {
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        Self::open_inner(original, None)
    }
    /// Accept a bounded host-inflated stream while retaining wrapper validation and original bytes.
    pub fn open_inflated(original: Vec<u8>, inner: Vec<u8>) -> Result<Self, Error> {
        crate::bamc::declared_size(&original)?;
        if inner.len() > MAX_INFLATED_BYTES {
            return Err(Error::TooLarge);
        }
        Self::open_inner(original, Some(inner))
    }
    fn open_inner(original: Vec<u8>, inner: Option<Vec<u8>>) -> Result<Self, Error> {
        let compressed = original.starts_with(b"BAMCV1  ");
        if !compressed && !original.starts_with(b"BAM V1  ") {
            return Err(Error::NotFormat);
        }
        let mut d = Self {
            original,
            inner,
            compressed,
            palette: [[0, 0, 0, 255]; 256],
            transparent: 0,
            frames: Vec::new(),
            sequences: Vec::new(),
            diagnostics: Vec::new(),
        };
        if compressed {
            if d.original.len() < 12 {
                d.issue("truncated-wrapper", None, "BAMC header is truncated");
                return Ok(d);
            }
            match d.inner.take().map_or_else(|| crate::bamc::decode(&d.original), Ok) {
                Ok(inner) => {
                    if inner.len() != offset(&d.original, 8)? {
                        d.issue("wrapper-size", None, "BAMC inflated size differs from its header");
                    }
                    d.inner = Some(inner);
                }
                Err(e) => {
                    d.issue("wrapper-stream", None, e.to_string());
                    return Ok(d);
                }
            }
            if !d.bytes().starts_with(b"BAM V1  ") {
                d.issue("inner-format", None, "BAMC payload is not BAM v1");
                return Ok(d);
            }
        }
        if d.bytes().len() < 24 {
            d.issue("truncated-header", None, "BAM header is truncated");
            return Ok(d);
        }
        d.read_tables();
        Ok(d)
    }
    fn issue(&mut self, code: &'static str, frame: Option<usize>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(code, frame, message));
    }
    fn read_tables(&mut self) {
        // Every offset is a u32; all table arithmetic is bounded before indexing.
        let b = self.bytes();
        let count = usize::from(u16_at(b, 8));
        let cycles = usize::from(b[10]);
        self.transparent = b[11];
        let (Ok(frame_at), Ok(palette_at), Ok(lut_at)) = (
            offset(self.bytes(), 12),
            offset(self.bytes(), 16),
            offset(self.bytes(), 20),
        ) else {
            self.issue("offset-limit", None, "BAM offsets exceed the address limit");
            return;
        };
        let stored = lut_at.saturating_sub(palette_at).div_euclid(4).min(256);
        for i in 0..stored {
            let Some(at) = palette_at.checked_add(i * 4) else {
                break;
            };
            if !range(self.bytes(), at, 4) {
                self.issue("palette-range", None, "BAM palette is truncated");
                break;
            }
            let b = self.bytes();
            self.palette[i] = [
                b[at + 2],
                b[at + 1],
                b[at],
                if b[at + 3] == 0 { 255 } else { b[at + 3] },
            ];
        }
        let available = self.bytes().len().saturating_sub(frame_at) / 12;
        if available < count {
            self.issue("frame-table", None, "BAM frame entry table is truncated");
        }
        let mut total = 0_usize;
        for i in 0..count.min(available) {
            let at = frame_at + i * 12;
            let b = self.bytes();
            let width = u32::from(u16_at(b, at));
            let height = u32::from(u16_at(b, at + 2));
            let packed = u32_at(b, at + 8);
            let start = usize::try_from(packed & 0x7fff_ffff).unwrap_or(usize::MAX);
            let rle = packed & 0x8000_0000 == 0;
            let area = pixel_count(width, height);
            let readable = area.as_ref().is_ok_and(|&n| {
                if rle {
                    n == 0 || start < b.len()
                } else {
                    range(b, start, n)
                }
            });
            let entry = FrameTable {
                width,
                height,
                offset_x: i32::from(i16_at(b, at + 4)),
                offset_y: i32::from(i16_at(b, at + 6)),
                start,
                rle,
                readable,
            };
            total = total.saturating_add(area.unwrap_or(MAX_ANIMATION_PIXELS + 1));
            self.frames.push(entry);
            if !readable {
                self.issue("frame-data", Some(i), "BAM frame exceeds its source or pixel limit");
            }
        }
        if total > MAX_ANIMATION_PIXELS {
            for f in &mut self.frames {
                f.readable = false;
            }
            self.issue(
                "animation-limit",
                None,
                "BAM declared pixels exceed the animation limit",
            );
        }
        let Some(cycle_at) = frame_at.checked_add(count * 12) else {
            self.issue("cycle-table", None, "BAM cycle table offset overflows");
            return;
        };
        for c in 0..cycles {
            let Some(at) = cycle_at.checked_add(c * 4).filter(|&at| range(self.bytes(), at, 4)) else {
                self.issue("cycle-table", None, "BAM cycle entry table is truncated");
                break;
            };
            let b = self.bytes();
            let len = usize::from(u16_at(b, at));
            let first = usize::from(u16_at(b, at + 2));
            let mut refs = Vec::new();
            for k in 0..len {
                let Some(p) = lut_at
                    .checked_add((first + k) * 2)
                    .filter(|&p| range(self.bytes(), p, 2))
                else {
                    self.issue("cycle-lookup", None, format!("BAM cycle {c} lookup is truncated"));
                    break;
                };
                let index = usize::from(u16_at(self.bytes(), p));
                refs.push(index);
            }
            if refs.iter().any(|&i| i >= count) {
                self.issue(
                    "frame-reference",
                    None,
                    format!("BAM cycle {c} references a missing frame"),
                );
            }
            self.sequences.push(refs);
        }
    }
    pub fn compressed(&self) -> bool {
        self.compressed
    }
    pub fn bytes(&self) -> &[u8] {
        self.inner.as_deref().unwrap_or(&self.original)
    }
    pub fn unchanged_bytes(&self) -> &[u8] {
        &self.original
    }
    /// Raw spans may share the original region only when edits cannot affect another frame or metadata.
    pub fn disjoint_raw_payloads(&self) -> bool {
        if self.compressed
            || !self.diagnostics.is_empty()
            || self.bytes().len() < 24
            || self.frames.iter().any(|f| f.rle || !f.readable)
        {
            return false;
        }
        let bytes = self.bytes();
        let (Ok(frame_at), Ok(palette_at), Ok(lut_at)) = (offset(bytes, 12), offset(bytes, 16), offset(bytes, 20))
        else {
            return false;
        };
        let cycles = usize::from(bytes[10]);
        let cycle_at = frame_at + self.frames.len() * 12;
        if !range(bytes, cycle_at, cycles * 4) {
            return false;
        }
        let refs = (0..cycles)
            .map(|i| {
                let at = cycle_at + i * 4;
                usize::from(u16_at(bytes, at)) + usize::from(u16_at(bytes, at + 2))
            })
            .max()
            .unwrap_or(0);
        let stored = lut_at.saturating_sub(palette_at).div_euclid(4).min(256);
        let (Some(palette_end), Some(lut_end)) = (palette_at.checked_add(stored * 4), lut_at.checked_add(refs * 2))
        else {
            return false;
        };
        let metadata_end = (cycle_at + cycles * 4).max(palette_end).max(lut_end).max(24);
        let mut spans = Vec::with_capacity(self.frames.len());
        for f in &self.frames {
            let Ok(length) = pixel_count(f.width, f.height) else {
                return false;
            };
            if length != 0 {
                if f.start < metadata_end {
                    return false;
                }
                let Some(end) = f.start.checked_add(length) else {
                    return false;
                };
                spans.push((f.start, end));
            }
        }
        spans.sort_unstable();
        spans.windows(2).all(|pair| pair[0].1 <= pair[1].0)
    }
    /// Patch stored anchors without reinflating an owned BAMC payload.
    pub fn set_offset(&mut self, index: usize, x: i32, y: i32) -> Result<(), Error> {
        let x_bytes = i16::try_from(x).map_err(|_| Error::TooLarge)?.to_le_bytes();
        let y_bytes = i16::try_from(y).map_err(|_| Error::TooLarge)?.to_le_bytes();
        let frame = self
            .frames
            .get(index)
            .ok_or_else(|| Error::Invalid("BAM frame index outside table".into()))?;
        if (frame.offset_x, frame.offset_y) == (x, y) {
            return Ok(());
        }
        if !self.diagnostics.is_empty() {
            return Err(Error::Invalid(
                "BAM source has diagnostics; rebuild it before stored-field edits".into(),
            ));
        }
        self.animation()?.validate()?;
        if self.bytes().len() > MAX_INFLATED_BYTES {
            return Err(Error::TooLarge);
        }
        let at = offset(self.bytes(), 12)?
            .checked_add(index.checked_mul(12).ok_or(Error::TooLarge)?)
            .and_then(|p| p.checked_add(4))
            .ok_or(Error::TooLarge)?;
        let mut inner = self.bytes().to_vec();
        inner
            .get_mut(at..at + 2)
            .ok_or_else(|| Error::Unreadable("BAM frame centre is truncated".into()))?
            .copy_from_slice(&x_bytes);
        inner
            .get_mut(at + 2..at + 4)
            .ok_or_else(|| Error::Unreadable("BAM frame centre is truncated".into()))?
            .copy_from_slice(&y_bytes);
        if self.compressed {
            self.original = crate::bamc::encode(&inner)?;
            self.inner = Some(inner);
        } else {
            self.original = inner;
        }
        self.frames[index].offset_x = x;
        self.frames[index].offset_y = y;
        Ok(())
    }
    pub fn decode(&self, index: usize) -> Result<Frame, Error> {
        let f = self
            .frames
            .get(index)
            .ok_or_else(|| Error::Invalid("BAM frame index outside table".into()))?;
        if !f.readable {
            return Err(Error::Unreadable("BAM frame is unreadable".into()));
        }
        let count = pixel_count(f.width, f.height)?;
        let mut pixels = vec![0; count];
        self.decode_into(index, &mut pixels)?;
        Ok(Frame {
            width: f.width,
            height: f.height,
            offset_x: f.offset_x,
            offset_y: f.offset_y,
            pixels,
        })
    }
    /// Decode directly into a caller-owned packet span.
    pub fn decode_into(&self, index: usize, out: &mut [u8]) -> Result<(), Error> {
        let f = self
            .frames
            .get(index)
            .ok_or_else(|| Error::Invalid("BAM frame index outside table".into()))?;
        if !f.readable {
            return Err(Error::Unreadable("BAM frame is unreadable".into()));
        }
        let count = pixel_count(f.width, f.height)?;
        if out.len() != count {
            return Err(Error::Invalid("BAM output span has the wrong length".into()));
        }
        if f.rle {
            decode_rle(self.bytes(), f.start, self.transparent, count, Some(out))?;
        } else {
            out.copy_from_slice(
                self.bytes()
                    .get(f.start..f.start + count)
                    .ok_or_else(|| Error::Unreadable("BAM raw frame is truncated".into()))?,
            );
        }
        Ok(())
    }
    pub fn decode_into_diagnosed(&mut self, index: usize, out: &mut [u8]) -> Result<(), Error> {
        let decoded = self.decode_into(index, out);
        if let Err(error) = &decoded {
            self.diagnose_decode(index, error);
        }
        decoded
    }
    pub fn raw_encoding(&self, index: usize) -> Result<&[u8], Error> {
        let f = self
            .frames
            .get(index)
            .ok_or_else(|| Error::Invalid("BAM frame index outside table".into()))?;
        let count = pixel_count(f.width, f.height)?;
        if f.rle && count == 0 {
            return Ok(&[]);
        }
        let length = if f.rle {
            decode_rle(self.bytes(), f.start, self.transparent, count, None)?
        } else {
            count
        };
        self.bytes()
            .get(f.start..f.start.checked_add(length).ok_or(Error::TooLarge)?)
            .ok_or_else(|| Error::Unreadable("BAM frame data is truncated".into()))
    }
    /// Record faults found only when a selected RLE payload is read.
    pub fn decode_diagnosed(&mut self, index: usize) -> Result<Frame, Error> {
        let decoded = self.decode(index);
        if let Err(error) = &decoded {
            self.diagnose_decode(index, error);
        }
        decoded
    }
    fn diagnose_decode(&mut self, index: usize, error: &Error) {
        if let Some(frame) = self.frames.get_mut(index) {
            frame.readable = false;
            if !self
                .diagnostics
                .iter()
                .any(|d| d.frame == Some(index) && d.code == "frame-decode")
            {
                self.issue("frame-decode", Some(index), error.to_string());
            }
        }
    }
    pub fn animation(&self) -> Result<Animation, Error> {
        Ok(Animation {
            model: ColourModel::Indexed,
            palette: Some(self.palette),
            frames: (0..self.frames.len())
                .map(|i| self.decode(i))
                .collect::<Result<_, _>>()?,
            sequences: self.sequences.clone(),
            fps: 15,
            ..Animation::default()
        })
    }
    pub fn write(&self, model: &Animation) -> Result<Vec<u8>, Error> {
        if self.matches(model) {
            return Ok(self.original.clone());
        }
        model.validate()?;
        let flags: Vec<_> = self.frames.iter().map(|f| f.rle).collect();
        let inner = encode(model, self.transparent, &flags)?;
        if self.compressed {
            crate::bamc::encode(&inner)
        } else {
            Ok(inner)
        }
    }
    /// Compare only fields BAM stores; playback rate and FRM direction offsets are host settings.
    pub fn matches(&self, model: &Animation) -> bool {
        model.model == ColourModel::Indexed
            && model.palette.as_ref() == Some(&self.palette)
            && model.sequences == self.sequences
            && model.frames.len() == self.frames.len()
            && model
                .frames
                .iter()
                .enumerate()
                .all(|(i, f)| self.decode(i).is_ok_and(|source| source == *f))
    }
}
fn decode_rle(
    b: &[u8],
    start: usize,
    transparent: u8,
    expected: usize,
    mut out: Option<&mut [u8]>,
) -> Result<usize, Error> {
    let mut written = 0;
    let mut at = start;
    while written < expected {
        let value = *b
            .get(at)
            .ok_or_else(|| Error::Unreadable("BAM RLE frame is truncated".into()))?;
        at += 1;
        let count = if value == transparent {
            let count = usize::from(
                *b.get(at)
                    .ok_or_else(|| Error::Unreadable("BAM RLE run is truncated".into()))?,
            ) + 1;
            at += 1;
            count
        } else {
            1
        };
        let end = (written + count).min(expected);
        if let Some(out) = out.as_deref_mut() {
            if count == 1 {
                out[written] = value;
            } else {
                out[written..end].fill(value);
            }
        }
        written = end;
    }
    Ok(at.saturating_sub(start))
}
fn encode_rle(pixels: &[u8], transparent: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < pixels.len() {
        let value = pixels[at];
        out.push(value);
        at += 1;
        if value == transparent {
            let mut run = 0_u8;
            while run < 255 && at < pixels.len() && pixels[at] == transparent {
                run += 1;
                at += 1;
            }
            out.push(run);
        }
    }
    out
}
pub fn encode(a: &Animation, transparent: u8, rle: &[bool]) -> Result<Vec<u8>, Error> {
    a.validate()?;
    if a.model != ColourModel::Indexed
        || a.frames.len() > usize::from(u16::MAX)
        || a.sequences.len() > usize::from(u8::MAX)
    {
        return Err(Error::Invalid(
            "BAM v1 requires indexed frames and representable table counts".into(),
        ));
    }
    let palette = a
        .palette
        .as_ref()
        .ok_or_else(|| Error::Invalid("BAM requires a palette".into()))?;
    if palette.iter().any(|c| c[3] == 0) {
        return Err(Error::Invalid(
            "BAM cannot represent zero alpha: stored zero means opaque".into(),
        ));
    }
    let mut lut = Vec::new();
    let mut cycles = Vec::new();
    for seq in &a.sequences {
        cycles.push((
            u16::try_from(seq.len()).map_err(|_| Error::TooLarge)?,
            u16::try_from(lut.len()).map_err(|_| Error::TooLarge)?,
        ));
        for &i in seq {
            lut.push(u16::try_from(i).map_err(|_| Error::TooLarge)?);
        }
    }
    let frame_at = 24;
    let palette_at = frame_at + a.frames.len() * 12 + a.sequences.len() * 4;
    let lut_at = palette_at + 1024;
    let mut cursor = lut_at
        .checked_add(lut.len().checked_mul(2).ok_or(Error::TooLarge)?)
        .ok_or(Error::TooLarge)?;
    let mut payloads = Vec::new();
    for (i, f) in a.frames.iter().enumerate() {
        u16::try_from(f.width).map_err(|_| Error::TooLarge)?;
        u16::try_from(f.height).map_err(|_| Error::TooLarge)?;
        i16::try_from(f.offset_x).map_err(|_| Error::TooLarge)?;
        i16::try_from(f.offset_y).map_err(|_| Error::TooLarge)?;
        let encoded = if rle.get(i).copied().unwrap_or(false) {
            encode_rle(&f.pixels, transparent)
        } else {
            f.pixels.clone()
        };
        let start = cursor;
        cursor = cursor
            .checked_add(encoded.len())
            .filter(|&n| n <= MAX_INFLATED_BYTES)
            .ok_or(Error::TooLarge)?;
        payloads.push((start, encoded));
    }
    let mut out = b"BAM V1  ".to_vec();
    out.extend(
        u16::try_from(a.frames.len())
            .map_err(|_| Error::TooLarge)?
            .to_le_bytes(),
    );
    out.push(u8::try_from(a.sequences.len()).map_err(|_| Error::TooLarge)?);
    out.push(transparent);
    for n in [frame_at, palette_at, lut_at] {
        out.extend(u32::try_from(n).map_err(|_| Error::TooLarge)?.to_le_bytes());
    }
    for (i, f) in a.frames.iter().enumerate() {
        out.extend(u16::try_from(f.width).map_err(|_| Error::TooLarge)?.to_le_bytes());
        out.extend(u16::try_from(f.height).map_err(|_| Error::TooLarge)?.to_le_bytes());
        out.extend(i16::try_from(f.offset_x).map_err(|_| Error::TooLarge)?.to_le_bytes());
        out.extend(i16::try_from(f.offset_y).map_err(|_| Error::TooLarge)?.to_le_bytes());
        let flag = if rle.get(i).copied().unwrap_or(false) {
            0
        } else {
            0x8000_0000
        };
        out.extend((u32::try_from(payloads[i].0).map_err(|_| Error::TooLarge)? | flag).to_le_bytes());
    }
    for (count, start) in cycles {
        out.extend(count.to_le_bytes());
        out.extend(start.to_le_bytes());
    }
    for &[r, g, b, alpha] in palette {
        out.extend([b, g, r, if alpha == 255 { 0 } else { alpha }]);
    }
    for i in lut {
        out.extend(i.to_le_bytes());
    }
    for (_, payload) in payloads {
        out.extend(payload);
    }
    Ok(out)
}
