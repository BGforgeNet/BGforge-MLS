//! Table-first FRM documents with selective pixels and strict serialization.
use image_core::{Animation, ColourModel, Diagnostic, Error, Frame, MAX_ANIMATION_PIXELS, pixel_count};
use std::{collections::BTreeMap, ops::Range, rc::Rc};

pub const SPEC: &str = include_str!("../spec/frm.json");
pub const HEADER: usize = 62;
pub const FACINGS: [&str; 6] = ["NE", "E", "SE", "SW", "W", "NW"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTable {
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub data: Range<usize>,
    pub readable: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frm {
    original: Vec<u8>,
    pub frames: Vec<FrameTable>,
    pub sequences: [Vec<usize>; 6],
    pub fps: u16,
    pub action_frame: u16,
    pub direction_x: [i16; 6],
    pub direction_y: [i16; 6],
    pub diagnostics: Vec<Diagnostic>,
}

/// A six-direction table projection that retains the original member documents.
#[derive(Debug)]
pub struct FrmSet {
    /// Source document and local frame index for each combined frame.
    pub frames: Vec<(Rc<Frm>, usize)>,
    /// Combined frame references in facing order.
    pub sequences: [Vec<usize>; 6],
    /// Playback rate from the first present member.
    pub fps: u16,
    /// Action frame from the first present member.
    pub action_frame: u16,
    /// Each member's first direction offset.
    pub direction_x: [i16; 6],
    /// Each member's first direction offset.
    pub direction_y: [i16; 6],
}
impl FrmSet {
    /// Combines validated tables without copying frame payloads.
    ///
    /// # Errors
    /// Refuses unreadable frames, inconsistent dimensions or an oversized combined animation.
    pub fn open(parts: &[Option<Rc<Frm>>; 6]) -> Result<Self, Error> {
        let first = parts.iter().flatten().next();
        let mut out = Self {
            frames: Vec::new(),
            sequences: std::array::from_fn(|_| Vec::new()),
            fps: first.map_or(0, |p| p.fps),
            action_frame: first.map_or(0, |p| p.action_frame),
            direction_x: [0; 6],
            direction_y: [0; 6],
        };
        let mut total = 0_usize;
        for (d, part) in parts.iter().enumerate() {
            let Some(part) = part else {
                continue;
            };
            for (i, frame) in part.frames.iter().enumerate() {
                if pixel_count(frame.width, frame.height)? != part.pixels(i)?.len() {
                    return Err(invalid());
                }
            }
            for &i in &part.sequences[0] {
                total = total.checked_add(part.frames[i].data.len()).ok_or(Error::TooLarge)?;
                if total > MAX_ANIMATION_PIXELS {
                    return Err(Error::TooLarge);
                }
                out.sequences[d].push(out.frames.len());
                out.frames.push((Rc::clone(part), i));
            }
            out.direction_x[d] = part.direction_x[0];
            out.direction_y[d] = part.direction_y[0];
        }
        Ok(out)
    }
    /// Materializes the combined animation for editing or serialization.
    ///
    /// # Errors
    /// Refuses a source frame whose payload is unavailable.
    pub fn animation(&self) -> Result<Animation, Error> {
        let frames = self
            .frames
            .iter()
            .map(|(source, i)| {
                let table = &source.frames[*i];
                Ok(Frame {
                    width: table.width,
                    height: table.height,
                    offset_x: table.offset_x,
                    offset_y: table.offset_y,
                    pixels: source.pixels(*i)?.to_vec(),
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Animation {
            frames,
            sequences: self.sequences.to_vec(),
            fps: self.fps,
            action_frame: self.action_frame,
            direction_x: self.direction_x,
            direction_y: self.direction_y,
            ..Animation::default()
        })
    }
}
fn u16be(b: &[u8], p: usize) -> u16 {
    u16::from_be_bytes([b[p], b[p + 1]])
}
fn i16be(b: &[u8], p: usize) -> i16 {
    i16::from_be_bytes([b[p], b[p + 1]])
}
fn u32be(b: &[u8], p: usize) -> u32 {
    u32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

impl Frm {
    /// Opens only version 4 identity; every subsequent source fault is diagnostic.
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        if original.get(..4) != Some(&[0, 0, 0, 4]) {
            return Err(Error::NotFormat);
        }
        let mut doc = Self {
            original,
            frames: Vec::new(),
            sequences: std::array::from_fn(|_| Vec::new()),
            fps: 0,
            action_frame: 0,
            direction_x: [0; 6],
            direction_y: [0; 6],
            diagnostics: Vec::new(),
        };
        if doc.original.len() < HEADER {
            doc.diagnostics
                .push(Diagnostic::new("truncated-header", None, "FRM needs a 62-byte header"));
            return Ok(doc);
        }
        let bytes = &doc.original;
        doc.fps = u16be(bytes, 4);
        doc.action_frame = u16be(bytes, 6);
        let count = usize::from(u16be(bytes, 8));
        let mut by_offset: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut total = 0_usize;
        let mut consumed = HEADER;
        for d in 0..6 {
            doc.direction_x[d] = i16be(bytes, 10 + d * 2);
            doc.direction_y[d] = i16be(bytes, 22 + d * 2);
            let offset = u32be(bytes, 34 + d * 4);
            if let Some(refs) = by_offset.get(&offset) {
                doc.sequences[d] = refs.clone();
                continue;
            }
            let mut refs = Vec::new();
            let mut cursor = usize::try_from(offset).ok().and_then(|o| HEADER.checked_add(o));
            for _ in 0..count {
                let Some(start) = cursor.filter(|&p| p.checked_add(12).is_some_and(|end| end <= bytes.len())) else {
                    doc.diagnostics.push(Diagnostic::new(
                        "truncated-frame-header",
                        None,
                        format!("Direction {d} has an unavailable frame header"),
                    ));
                    break;
                };
                let width = u32::from(u16be(bytes, start));
                let height = u32::from(u16be(bytes, start + 2));
                let size = usize::try_from(u32be(bytes, start + 4)).map_err(|_| Error::TooLarge)?;
                let data_start = start + 12;
                let end = data_start.checked_add(size);
                let index = doc.frames.len();
                let mut readable = true;
                match pixel_count(width, height) {
                    Ok(n) => {
                        total = total.saturating_add(n);
                        if n != size {
                            doc.diagnostics.push(Diagnostic::new(
                                "pixel-size",
                                Some(index),
                                "Frame byte count differs from dimensions",
                            ));
                        }
                        if total > MAX_ANIMATION_PIXELS {
                            readable = false;
                        }
                    }
                    Err(_) => readable = false,
                }
                if !readable {
                    doc.diagnostics.push(Diagnostic::new(
                        "allocation-limit",
                        Some(index),
                        "Frame exceeds pixel allocation limits",
                    ));
                }
                if end.is_none_or(|p| p > bytes.len()) {
                    readable = false;
                    doc.diagnostics.push(Diagnostic::new(
                        "truncated-pixels",
                        Some(index),
                        "Frame payload is outside the file",
                    ));
                }
                doc.frames.push(FrameTable {
                    width,
                    height,
                    offset_x: i32::from(i16be(bytes, start + 8)),
                    offset_y: i32::from(i16be(bytes, start + 10)),
                    data: data_start..end.unwrap_or(data_start),
                    readable,
                });
                refs.push(index);
                if let Some(end) = end {
                    consumed = consumed.max(end.min(bytes.len()));
                }
                cursor = end;
                if !readable {
                    break;
                }
            }
            by_offset.insert(offset, refs.clone());
            doc.sequences[d] = refs;
        }
        let declared = usize::try_from(u32be(bytes, 58)).map_err(|_| Error::TooLarge)?;
        if declared != consumed - HEADER {
            doc.diagnostics.push(Diagnostic::new(
                "frame-area-size",
                None,
                "Declared frame area differs from accessible records",
            ));
        }
        if consumed < bytes.len() {
            doc.diagnostics.push(Diagnostic::new(
                "trailing-bytes",
                None,
                format!("{} bytes follow the frame records", bytes.len() - consumed),
            ));
        }
        Ok(doc)
    }
    pub fn original(&self) -> &[u8] {
        &self.original
    }
    pub fn pixels(&self, index: usize) -> Result<&[u8], Error> {
        let f = self
            .frames
            .get(index)
            .filter(|f| f.readable)
            .ok_or_else(|| Error::Unreadable("Frame is unavailable".into()))?;
        self.original
            .get(f.data.clone())
            .ok_or_else(|| Error::Unreadable("Frame payload is outside the file".into()))
    }
    /// X is in half-pixel units, Y in pixels. Motion deltas do not affect static anchors.
    pub fn anchor(&self, index: usize, direction: usize) -> Result<(i32, i32), Error> {
        let f = self
            .frames
            .get(index)
            .ok_or_else(|| Error::Invalid("Frame index outside table".into()))?;
        let x = self
            .direction_x
            .get(direction)
            .ok_or_else(|| Error::Invalid("Direction outside table".into()))?;
        Ok((
            i32::try_from(f.width).map_err(|_| Error::TooLarge)? - 2 * i32::from(*x),
            i32::try_from(f.height).map_err(|_| Error::TooLarge)? - 1 - i32::from(self.direction_y[direction]),
        ))
    }
    pub fn animation(&self) -> Result<Animation, Error> {
        let frames = self
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                Ok(Frame {
                    width: f.width,
                    height: f.height,
                    offset_x: f.offset_x,
                    offset_y: f.offset_y,
                    pixels: self.pixels(i)?.to_vec(),
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Animation {
            frames,
            sequences: self.sequences.to_vec(),
            fps: self.fps,
            action_frame: self.action_frame,
            direction_x: self.direction_x,
            direction_y: self.direction_y,
            ..Animation::default()
        })
    }
}
fn invalid() -> Error {
    Error::Invalid("FRM requires six equal-length indexed sequences and representable fields".into())
}
pub fn encode(anim: &Animation) -> Result<Vec<u8>, Error> {
    anim.validate_references()?;
    let count = anim.sequences.first().map_or(0, Vec::len);
    if anim.model != ColourModel::Indexed
        || anim.sequences.len() != 6
        || anim.sequences.iter().any(|s| s.len() != count)
    {
        return Err(invalid());
    }
    let mut out = vec![0; HEADER];
    out[..4].copy_from_slice(&4_u32.to_be_bytes());
    out[4..6].copy_from_slice(&anim.fps.to_be_bytes());
    out[6..8].copy_from_slice(&anim.action_frame.to_be_bytes());
    out[8..10].copy_from_slice(&u16::try_from(count).map_err(|_| invalid())?.to_be_bytes());
    let mut offsets = BTreeMap::<&[usize], u32>::new();
    for d in 0..6 {
        out[10 + d * 2..12 + d * 2].copy_from_slice(&anim.direction_x[d].to_be_bytes());
        out[22 + d * 2..24 + d * 2].copy_from_slice(&anim.direction_y[d].to_be_bytes());
        let refs = &anim.sequences[d];
        let offset = if let Some(&offset) = offsets.get(refs.as_slice()) {
            offset
        } else {
            let offset = u32::try_from(out.len() - HEADER).map_err(|_| Error::TooLarge)?;
            offsets.insert(refs, offset);
            for &index in refs {
                let f = &anim.frames[index];
                out.extend(u16::try_from(f.width).map_err(|_| invalid())?.to_be_bytes());
                out.extend(u16::try_from(f.height).map_err(|_| invalid())?.to_be_bytes());
                out.extend(
                    u32::try_from(f.pixels.len())
                        .map_err(|_| Error::TooLarge)?
                        .to_be_bytes(),
                );
                out.extend(i16::try_from(f.offset_x).map_err(|_| invalid())?.to_be_bytes());
                out.extend(i16::try_from(f.offset_y).map_err(|_| invalid())?.to_be_bytes());
                out.extend(&f.pixels);
            }
            offset
        };
        out[34 + d * 4..38 + d * 4].copy_from_slice(&offset.to_be_bytes());
    }
    let area = u32::try_from(out.len() - HEADER).map_err(|_| Error::TooLarge)?;
    out[58..62].copy_from_slice(&area.to_be_bytes());
    Ok(out)
}
pub fn split(anim: &Animation) -> Result<[Animation; 6], Error> {
    anim.validate_references()?;
    let mut result = std::array::from_fn(|_| Animation::default());
    for (d, part) in result.iter_mut().enumerate() {
        let refs = anim.sequences.get(d).map_or(&[][..], Vec::as_slice);
        part.frames = refs.iter().map(|&i| anim.frames[i].clone()).collect();
        part.sequences = vec![(0..refs.len()).collect(); 6];
        part.palette = anim.palette;
        part.fps = anim.fps;
        part.action_frame = anim.action_frame;
        part.direction_x.fill(anim.direction_x[d]);
        part.direction_y.fill(anim.direction_y[d]);
    }
    Ok(result)
}
pub fn combine(parts: &[Option<Animation>; 6]) -> Result<Animation, Error> {
    let mut out = Animation::default();
    let mut have_meta = false;
    for (d, part) in parts.iter().enumerate() {
        let Some(part) = part else {
            continue;
        };
        part.validate_references()?;
        if !have_meta {
            out.fps = part.fps;
            out.action_frame = part.action_frame;
            have_meta = true;
        }
        for &i in part.sequences.first().map_or(&[][..], Vec::as_slice) {
            out.sequences[d].push(out.frames.len());
            out.frames.push(part.frames[i].clone());
        }
        out.direction_x[d] = part.direction_x[0];
        out.direction_y[d] = part.direction_y[0];
    }
    out.validate()?;
    Ok(out)
}
