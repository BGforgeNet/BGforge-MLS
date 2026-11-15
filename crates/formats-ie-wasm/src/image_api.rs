//! Image handle ownership and byte transport at the raw module boundary.
mod ie;
use formats_ie::{
    diagnostic::{Code, Diagnostic, Severity},
    store::Failure,
};
use image_core::{
    Animation, ColourModel, Error, Frame, Palette,
    interchange::{self, Manifest},
    packet::{self, PacketFrame},
    png::Png,
};
use image_fallout::{
    frm::{self, Frm, FrmSet},
    pal::Pal,
};
use image_ie::{bam::Bam, bmp::Bmp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug)]
enum Document {
    Frm(Rc<Frm>),
    FrmSet(FrmSet),
    Pal(Pal),
    Png(Png),
    Bam(Bam),
    Bmp(Bmp),
    Edited(Animation),
}
#[derive(Debug, Default)]
pub(super) struct Images {
    next: u32,
    documents: BTreeMap<u32, Document>,
    manifests: BTreeMap<u32, Manifest>,
    frame_packets: BTreeMap<u32, CachedFrames>,
}
/// One immutable batch per document bounds retained decode storage by its latest request.
#[derive(Debug)]
struct CachedFrames {
    indices: Selection,
    revision: u32,
    packet: Rc<Vec<u8>>,
}
#[derive(Debug)]
enum Selection {
    Selected(Vec<u8>),
    Source,
}
fn failure(e: Error) -> Failure {
    Failure::Refused(vec![Diagnostic {
        severity: Severity::Error,
        code: if e == Error::NotFormat {
            Code::NotFormat
        } else {
            Code::SectionUnreadable
        },
        path: None,
        message: e.to_string(),
    }])
}
fn json_bytes<T: Serialize>(v: &T) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(v).map_err(|e| Failure::BadInput(e.to_string()))
}
fn parse<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, Failure> {
    serde_json::from_slice(bytes).map_err(|e| Failure::BadInput(e.to_string()))
}
fn batch_budget(total: &mut usize, bytes: usize) -> Result<(), Failure> {
    *total = total
        .checked_add(bytes)
        .filter(|&n| n <= image_core::MAX_INFLATED_BYTES)
        .ok_or_else(|| failure(Error::TooLarge))?;
    Ok(())
}

fn frm_open_packet(handle: u32, d: &Frm) -> Result<Vec<u8>, Failure> {
    table_packet(
        TableHeader {
            handle,
            fps: d.fps,
            action_frame: d.action_frame,
            sequences: &d.sequences,
            direction_x: &d.direction_x,
            direction_y: &d.direction_y,
        },
        d.frames.iter().map(|f| (f, f.data.start)),
        &d.diagnostics,
    )
}
fn set_open_packet(handle: u32, d: &FrmSet) -> Result<Vec<u8>, Failure> {
    table_packet(
        TableHeader {
            handle,
            fps: d.fps,
            action_frame: d.action_frame,
            sequences: &d.sequences,
            direction_x: &d.direction_x,
            direction_y: &d.direction_y,
        },
        d.frames.iter().map(|(source, i)| (&source.frames[*i], 0)),
        &[],
    )
}
fn bam_open_packet(handle: u32, d: &Bam) -> Result<Vec<u8>, Failure> {
    let diagnostics = if d.diagnostics.is_empty() {
        Vec::new()
    } else {
        json_bytes(&d.diagnostics)?
    };
    let mut size = 44_usize;
    batch_budget(
        &mut size,
        d.frames.len().checked_mul(28).ok_or_else(|| failure(Error::TooLarge))?,
    )?;
    batch_budget(
        &mut size,
        d.sequences
            .len()
            .checked_mul(4)
            .ok_or_else(|| failure(Error::TooLarge))?,
    )?;
    for seq in &d.sequences {
        batch_budget(
            &mut size,
            seq.len().checked_mul(4).ok_or_else(|| failure(Error::TooLarge))?,
        )?;
    }
    batch_budget(&mut size, diagnostics.len())?;
    let mut out = Vec::with_capacity(size);
    out.extend(b"BMT1");
    let word = |out: &mut Vec<u8>, n: usize| -> Result<(), Failure> {
        out.extend(u32::try_from(n).map_err(|_| failure(Error::TooLarge))?.to_le_bytes());
        Ok(())
    };
    for n in [1, handle] {
        out.extend(n.to_le_bytes());
    }
    word(&mut out, d.frames.len())?;
    word(&mut out, d.sequences.len())?;
    for n in [u32::from(d.transparent), u32::from(d.compressed()), 1] {
        out.extend(n.to_le_bytes());
    }
    word(&mut out, diagnostics.len())?;
    out.extend(28_u32.to_le_bytes());
    out.extend(d.bytes().get(12..16).map_or([0; 4], |b| [b[0], b[1], b[2], b[3]]));
    for f in &d.frames {
        out.extend(f.width.to_le_bytes());
        out.extend(f.height.to_le_bytes());
        out.extend(f.offset_x.to_le_bytes());
        out.extend(f.offset_y.to_le_bytes());
        out.extend(u32::from(f.readable).to_le_bytes());
        word(&mut out, f.start)?;
        out.extend(u32::from(f.rle).to_le_bytes());
    }
    for seq in &d.sequences {
        word(&mut out, seq.len())?;
    }
    for &index in d.sequences.iter().flatten() {
        word(&mut out, index)?;
    }
    out.extend(diagnostics);
    Ok(out)
}
struct TableHeader<'a> {
    handle: u32,
    fps: u16,
    action_frame: u16,
    sequences: &'a [Vec<usize>; 6],
    direction_x: &'a [i16; 6],
    direction_y: &'a [i16; 6],
}
fn table_packet<'a>(
    header: TableHeader<'_>,
    frames: impl ExactSizeIterator<Item = (&'a frm::FrameTable, usize)>,
    diagnostics: &[image_core::Diagnostic],
) -> Result<Vec<u8>, Failure> {
    let TableHeader {
        handle,
        fps,
        action_frame,
        sequences,
        direction_x,
        direction_y,
    } = header;
    let diagnostics = if diagnostics.is_empty() {
        Vec::new()
    } else {
        json_bytes(&diagnostics)?
    };
    let mut out = Vec::new();
    out.extend(b"FMT1");
    for n in [1, handle, u32::from(fps), u32::from(action_frame)] {
        out.extend(n.to_le_bytes());
    }
    let word = |out: &mut Vec<u8>, n: usize| -> Result<(), Failure> {
        out.extend(u32::try_from(n).map_err(|_| failure(Error::TooLarge))?.to_le_bytes());
        Ok(())
    };
    word(&mut out, frames.len())?;
    word(&mut out, diagnostics.len())?;
    for s in sequences {
        word(&mut out, s.len())?;
    }
    for &n in direction_x.iter().chain(direction_y) {
        out.extend(i32::from(n).to_le_bytes());
    }
    for (f, start) in frames {
        out.extend(f.width.to_le_bytes());
        out.extend(f.height.to_le_bytes());
        out.extend(f.offset_x.to_le_bytes());
        out.extend(f.offset_y.to_le_bytes());
        out.extend(u32::from(f.readable).to_le_bytes());
        word(&mut out, start)?;
        word(&mut out, f.data.len())?;
    }
    for &i in sequences.iter().flatten() {
        word(&mut out, i)?;
    }
    out.extend(diagnostics);
    Ok(out)
}

pub(super) fn default_palette() -> Result<Vec<u8>, Failure> {
    let d = Pal::open(image_fallout::pal::DEFAULT_BYTES.to_vec(), false).map_err(failure)?;
    packet::pack(&[], d.palette(), 1, 0).map_err(failure)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrmMetadata<'a> {
    handle: u32,
    format: &'static str,
    model: &'static str,
    fps: u16,
    action_frame: u16,
    direction_x: &'a [i16; 6],
    direction_y: &'a [i16; 6],
    sequences: &'a [Vec<usize>; 6],
    frames: Vec<FrmFrameMetadata>,
    diagnostics: &'a [image_core::Diagnostic],
    palette_revision: u32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrmFrameMetadata {
    width: u32,
    height: u32,
    offset_x: i32,
    offset_y: i32,
    readable: bool,
    start: usize,
    length: usize,
}
impl Document {
    #[inline(never)]
    fn table_frames(&self, requested: &[u32], known: u32) -> Result<Vec<u8>, Failure> {
        let mut budget = packet::HEADER;
        batch_budget(
            &mut budget,
            requested
                .len()
                .checked_mul(packet::RECORD)
                .ok_or_else(|| failure(Error::TooLarge))?,
        )?;
        let frames = requested
            .iter()
            .map(|&i| {
                let index = usize::try_from(i).map_err(|_| failure(Error::TooLarge))?;
                let (source, local, direction) = match self {
                    Self::Frm(d) => (
                        d.as_ref(),
                        index,
                        d.sequences.iter().position(|s| s.contains(&index)).unwrap_or(0),
                    ),
                    Self::FrmSet(d) => {
                        let (source, local) = d
                            .frames
                            .get(index)
                            .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
                        (source.as_ref(), *local, 0)
                    }
                    Self::Pal(_) | Self::Png(_) | Self::Bam(_) | Self::Bmp(_) | Self::Edited(_) => {
                        return Err(Failure::BadInput("Image has no FRM tables".into()));
                    }
                };
                let f = source
                    .frames
                    .get(local)
                    .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
                let anchor = source.anchor(local, direction).map_err(failure)?;
                batch_budget(&mut budget, if f.readable { f.data.len() } else { 0 })?;
                Ok(PacketFrame {
                    index: i,
                    width: f.width,
                    height: f.height,
                    offset_x: f.offset_x,
                    offset_y: f.offset_y,
                    pixels: source.pixels(local).unwrap_or_default(),
                    model: ColourModel::Indexed,
                    anchor_x2: anchor.0,
                    anchor_y: anchor.1,
                    readable: f.readable,
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        packet::pack(&frames, None, 0, known).map_err(failure)
    }
    fn animation(&self) -> Result<Animation, Error> {
        match self {
            Self::Bam(d) => d.animation(),
            Self::Bmp(d) => Ok(Animation {
                model: ColourModel::Rgba,
                palette: None,
                frames: vec![d.decode()?],
                sequences: vec![vec![0]],
                ..Animation::default()
            }),
            Self::Frm(d) => d.animation(),
            Self::FrmSet(d) => d.animation(),
            Self::Edited(a) => Ok(a.clone()),
            Self::Png(d) => {
                let p = d.decode()?;
                Ok(Animation {
                    model: p.model,
                    palette: p.palette,
                    frames: vec![p.frame],
                    sequences: vec![vec![0]],
                    ..Animation::default()
                })
            }
            Self::Pal(_) => Err(Error::Invalid("A palette has no frames".into())),
        }
    }
    fn metadata(&self, handle: u32) -> Result<Vec<u8>, Failure> {
        match self {
            Self::Bam(d) => json_bytes(
                &json!({"handle": handle, "format": "bam", "model": "indexed", "fps": 15,
                "transparentIndex": d.transparent, "compressed": d.compressed(), "sequences": d.sequences,
                "frames": d.frames.iter().map(|f| json!({"width":f.width,"height":f.height,"offsetX":f.offset_x,"offsetY":f.offset_y,"readable":f.readable,"start":f.start,"rleEncoded":f.rle})).collect::<Vec<_>>(),
                "diagnostics": d.diagnostics, "paletteRevision": 1}),
            ),
            Self::Bmp(d) => json_bytes(
                &json!({"handle":handle,"format":"bmp","model":"rgba","frames":[{"width":d.width,"height":d.height,"offsetX":0,"offsetY":0,"readable":d.readable()}],"sequences":[[0]],"diagnostics":d.diagnostics,"paletteRevision":u32::from(d.palette.is_some()),"paletteLength":d.palette_len}),
            ),
            Self::Frm(d) => json_bytes(&FrmMetadata {
                handle,
                format: "frm",
                model: "indexed",
                fps: d.fps,
                action_frame: d.action_frame,
                direction_x: &d.direction_x,
                direction_y: &d.direction_y,
                sequences: &d.sequences,
                frames: d
                    .frames
                    .iter()
                    .map(|f| FrmFrameMetadata {
                        width: f.width,
                        height: f.height,
                        offset_x: f.offset_x,
                        offset_y: f.offset_y,
                        readable: f.readable,
                        start: f.data.start,
                        length: f.data.len(),
                    })
                    .collect(),
                diagnostics: &d.diagnostics,
                palette_revision: 0,
            }),
            Self::FrmSet(d) => json_bytes(&FrmMetadata {
                handle,
                format: "frm",
                model: "indexed",
                fps: d.fps,
                action_frame: d.action_frame,
                direction_x: &d.direction_x,
                direction_y: &d.direction_y,
                sequences: &d.sequences,
                frames: d
                    .frames
                    .iter()
                    .map(|(source, i)| {
                        let f = &source.frames[*i];
                        FrmFrameMetadata {
                            width: f.width,
                            height: f.height,
                            offset_x: f.offset_x,
                            offset_y: f.offset_y,
                            readable: f.readable,
                            start: 0,
                            length: f.data.len(),
                        }
                    })
                    .collect(),
                diagnostics: &[],
                palette_revision: 0,
            }),
            Self::Pal(d) => json_bytes(
                &json!({"handle":handle,"format":"pal","model":"indexed","frames":[],"sequences":[],"diagnostics":d.diagnostics,"paletteRevision":u32::from(d.palette().is_some())}),
            ),
            Self::Png(d) => json_bytes(
                &json!({"handle":handle,"format":"png","model":d.model,"frames":[{"width":d.width,"height":d.height,"offsetX":0,"offsetY":0,"readable":d.model.is_some()}],"sequences":[[0]],"diagnostics":d.diagnostics,"paletteRevision":u32::from(d.model==Some(ColourModel::Indexed))}),
            ),
            Self::Edited(a) => json_bytes(
                &json!({"handle":handle,"format":"frm","model":a.model,"fps":a.fps,"actionFrame":a.action_frame,"directionX":a.direction_x,"directionY":a.direction_y,"sequences":a.sequences,"frames":a.frames.iter().map(|f|json!({"width":f.width,"height":f.height,"offsetX":f.offset_x,"offsetY":f.offset_y,"readable":true})).collect::<Vec<_>>(),"diagnostics":[],"paletteRevision":u32::from(a.palette.is_some())}),
            ),
        }
    }
}
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
enum Op {
    Compose {
        handles: Vec<u32>,
        transparent: u8,
    },
    Bytes,
    Encode,
    Metadata,
    InnerBytes,
    RawFrames,
    RawFrame {
        index: usize,
    },
    BamCombine {
        east: u32,
    },
    BamSplit {
        stride: usize,
        #[serde(rename = "baseSlots")]
        base_slots: usize,
    },
    Offset {
        index: usize,
        x: i32,
        y: i32,
    },
    Fps {
        fps: u16,
    },
    Split,
    Combine {
        handles: [Option<u32>; 6],
    },
}
impl Images {
    pub(super) fn bam_read(original: Vec<u8>, inner: Vec<u8>) -> Result<Vec<u8>, Failure> {
        let mut b = if inner.is_empty() {
            Bam::open(original)
        } else {
            Bam::open_inflated(original, inner)
        }
        .map_err(failure)?;
        let requested = (0..b.frames.len())
            .map(|i| u32::try_from(i).map_err(|_| failure(Error::TooLarge)))
            .collect::<Result<Vec<_>, _>>()?;
        Self::bam_packet(&mut b, &requested, 0, true)
    }
    pub(super) fn open_inflated(&mut self, original: Vec<u8>, inner: Vec<u8>) -> Result<Vec<u8>, Failure> {
        self.insert_with(
            Document::Bam(Bam::open_inflated(original, inner).map_err(failure)?),
            true,
        )
    }
    pub(super) fn encode(&self, bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
        let mut extra: Encode = parse(options)?;
        if let Some(handle) = extra.source_handle {
            let Document::Bam(source) = self.documents.get(&handle).ok_or(Failure::BadHandle(handle))? else {
                return Err(Failure::BadInput("Image source is not BAM".into()));
            };
            let animation = model_payload(bytes, &mut extra)?;
            return encode_bam(&animation, &extra, Some(source));
        }
        encode(bytes, extra)
    }
    fn next_handle(&mut self) -> Result<u32, Failure> {
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| Failure::BadInput("Image handle space exhausted".into()))?;
        Ok(self.next)
    }
    fn insert(&mut self, d: Document) -> Result<Vec<u8>, Failure> {
        self.insert_with(d, false)
    }
    fn insert_with(&mut self, d: Document, packed: bool) -> Result<Vec<u8>, Failure> {
        self.next_handle()?;
        let out = match (&d, packed) {
            (Document::Frm(d), true) => frm_open_packet(self.next, d)?,
            (Document::FrmSet(d), true) => set_open_packet(self.next, d)?,
            (Document::Bam(d), true) => bam_open_packet(self.next, d)?,
            _ => d.metadata(self.next)?,
        };
        self.documents.insert(self.next, d);
        Ok(out)
    }
    pub(super) fn open(&mut self, bytes: &[u8], format: u32) -> Result<Vec<u8>, Failure> {
        self.open_bytes(bytes.to_vec(), format, false)
    }
    pub(super) fn open_owned(&mut self, bytes: Vec<u8>, format: u32) -> Result<Vec<u8>, Failure> {
        if format == 6 {
            let source = Frm::open(bytes).map_err(failure)?;
            let handle = self.next_handle()?;
            self.documents.insert(handle, Document::Frm(Rc::new(source)));
            return Ok(handle.to_le_bytes().to_vec());
        }
        self.open_bytes(bytes, format, true)
    }
    fn open_bytes(&mut self, bytes: Vec<u8>, format: u32, packed: bool) -> Result<Vec<u8>, Failure> {
        if format == 4 {
            let files = interchange::unpack_files(&bytes).map_err(failure)?;
            let (animation, manifest) = interchange::import_directory(&files).map_err(failure)?;
            let out = self.insert(Document::Edited(animation))?;
            let mut meta: Value = parse(&out)?;
            meta["manifest"] = serde_json::to_value(&manifest).map_err(|e| Failure::BadInput(e.to_string()))?;
            self.manifests.insert(self.next, manifest);
            return json_bytes(&meta);
        }
        let d = match format {
            1 => Document::Frm(Rc::new(Frm::open(bytes).map_err(failure)?)),
            2 => Document::Pal(Pal::open(bytes, true).map_err(failure)?),
            3 => Document::Png(Png::open(bytes).map_err(failure)?),
            7 => Document::Bam(Bam::open(bytes).map_err(failure)?),
            8 => Document::Bmp(Bmp::open(bytes).map_err(failure)?),
            5 => Document::Pal(Pal::open(image_fallout::pal::DEFAULT_BYTES.to_vec(), false).map_err(failure)?),
            _ => return Err(Failure::BadInput("Unknown image format".into())),
        };
        self.insert_with(d, packed)
    }
    pub(super) fn free(&mut self, h: u32) -> Result<Vec<u8>, Failure> {
        self.documents.remove(&h).ok_or(Failure::BadHandle(h))?;
        self.manifests.remove(&h);
        self.frame_packets.remove(&h);
        Ok(Vec::new())
    }
    pub(super) fn combine_tables(&mut self, handles: &[u8]) -> Result<Vec<u8>, Failure> {
        let words = handles.as_chunks::<4>();
        if words.0.len() != 6 || !words.1.is_empty() {
            return Err(Failure::BadInput("FRM sets require six handles".into()));
        }
        let mut parts = std::array::from_fn(|_| None);
        for (i, bytes) in words.0.iter().enumerate() {
            let handle = u32::from_le_bytes(*bytes);
            if handle != 0 {
                let d = self.documents.get(&handle).ok_or(Failure::BadHandle(handle))?;
                let Document::Frm(d) = d else {
                    return Err(Failure::BadInput("FRM set member is not a source document".into()));
                };
                parts[i] = Some(Rc::clone(d));
            }
        }
        self.insert_with(Document::FrmSet(FrmSet::open(&parts).map_err(failure)?), true)
    }
    pub(super) fn create(&mut self, bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
        let mut options: Encode = parse(options)?;
        if options.format == "bamv2-source" {
            let (animation, diagnostics) = ie::source_animation(bytes)?;
            let metadata = self.insert(Document::Edited(animation))?;
            let mut metadata: Value = parse(&metadata)?;
            metadata["diagnostics"] =
                serde_json::to_value(diagnostics).map_err(|e| Failure::BadInput(e.to_string()))?;
            return json_bytes(&metadata);
        }
        let animation = model(bytes, &mut options)?;
        self.insert(Document::Edited(animation))
    }
    pub(super) fn call(&mut self, h: u32, options: &[u8]) -> Result<Vec<u8>, Failure> {
        self.frame_packets.remove(&h);
        let op: Op = parse(options)?;
        if let Op::Compose { handles, transparent } = op {
            let animations = handles
                .iter()
                .map(|handle| {
                    self.documents
                        .get(handle)
                        .ok_or(Failure::BadHandle(*handle))?
                        .animation()
                        .map_err(failure)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let parts = animations.iter().collect::<Vec<_>>();
            return match image_core::set_composition::compose(&parts, transparent).map_err(failure)? {
                Some(animation) => self.insert(Document::Edited(animation)),
                None => Ok(b"null".to_vec()),
            };
        }
        if let Op::BamCombine { east } = op {
            let Document::Bam(base) = self.documents.get(&h).ok_or(Failure::BadHandle(h))? else {
                return Err(Failure::BadInput("BAM pair requires BAM sources".into()));
            };
            let Document::Bam(east) = self.documents.get(&east).ok_or(Failure::BadHandle(east))? else {
                return Err(Failure::BadInput("BAM pair requires BAM sources".into()));
            };
            let animation = image_ie::pair::combine(
                &base.animation().map_err(failure)?,
                &east.animation().map_err(failure)?,
                base.transparent,
                east.transparent,
            )
            .map_err(failure)?;
            let flags = base
                .frames
                .iter()
                .chain(&east.frames)
                .map(|f| f.rle)
                .collect::<Vec<_>>();
            let bytes = image_ie::bam::encode(&animation, base.transparent, &flags).map_err(failure)?;
            return self.insert(Document::Bam(Bam::open(bytes).map_err(failure)?));
        }
        if let Op::BamSplit { stride, base_slots } = op {
            let Document::Bam(source) = self.documents.get(&h).ok_or(Failure::BadHandle(h))? else {
                return Err(Failure::BadInput("BAM split requires a BAM source".into()));
            };
            let (base, east) = image_ie::pair::split_mapped(
                &source.animation().map_err(failure)?,
                image_ie::pair::Blocks { stride, base_slots },
            )
            .map_err(failure)?;
            let mut parts = Vec::new();
            for part in [base, east] {
                let flags = part.sources.iter().map(|&i| source.frames[i].rle).collect::<Vec<_>>();
                parts.push(image_ie::bam::encode(&part.animation, source.transparent, &flags).map_err(failure)?);
            }
            let mut metadata = Vec::new();
            for bytes in parts {
                metadata.push(parse::<Value>(
                    &self.insert(Document::Bam(Bam::open(bytes).map_err(failure)?))?,
                )?);
            }
            return json_bytes(&metadata);
        }
        if let Op::Combine { handles } = op {
            let mut sources = std::array::from_fn(|_| None);
            let mut table_only = true;
            for (i, h) in handles.iter().enumerate() {
                if let Some(h) = h {
                    match self.documents.get(h).ok_or(Failure::BadHandle(*h))? {
                        Document::Frm(d) => sources[i] = Some(Rc::clone(d)),
                        Document::FrmSet(_)
                        | Document::Pal(_)
                        | Document::Png(_)
                        | Document::Bam(_)
                        | Document::Bmp(_)
                        | Document::Edited(_) => {
                            table_only = false;
                        }
                    }
                }
            }
            if table_only {
                return self.insert(Document::FrmSet(FrmSet::open(&sources).map_err(failure)?));
            }
            let mut parts = std::array::from_fn(|_| None);
            for (i, h) in handles.iter().enumerate() {
                if let Some(h) = h {
                    parts[i] = Some(
                        self.documents
                            .get(h)
                            .ok_or(Failure::BadHandle(*h))?
                            .animation()
                            .map_err(failure)?,
                    );
                }
            }
            return self.insert(Document::Edited(frm::combine(&parts).map_err(failure)?));
        }
        let d = self.documents.get_mut(&h).ok_or(Failure::BadHandle(h))?;
        match op {
            Op::Compose { .. } => Err(Failure::BadInput("Composition requires source handles".into())),
            Op::Metadata => d.metadata(h),
            Op::RawFrames => {
                let Document::Bam(b) = d else {
                    return Err(Failure::BadInput("Only BAM has encoded frame spans".into()));
                };
                let mut size = 4_usize;
                batch_budget(
                    &mut size,
                    b.frames.len().checked_mul(4).ok_or_else(|| failure(Error::TooLarge))?,
                )?;
                let spans = (0..b.frames.len())
                    .map(|i| b.raw_encoding(i).map_err(failure))
                    .collect::<Result<Vec<_>, _>>()?;
                for span in &spans {
                    batch_budget(&mut size, span.len())?;
                }
                let mut out = Vec::with_capacity(size);
                out.extend(
                    u32::try_from(spans.len())
                        .map_err(|_| failure(Error::TooLarge))?
                        .to_le_bytes(),
                );
                for span in &spans {
                    out.extend(
                        u32::try_from(span.len())
                            .map_err(|_| failure(Error::TooLarge))?
                            .to_le_bytes(),
                    );
                }
                for span in spans {
                    out.extend(span);
                }
                Ok(out)
            }
            Op::InnerBytes => {
                if let Document::Bam(b) = d {
                    Ok(b.bytes().to_vec())
                } else {
                    Err(Failure::BadInput("Only BAM has inner bytes".into()))
                }
            }
            Op::RawFrame { index } => {
                if let Document::Bam(b) = d {
                    Ok(b.raw_encoding(index).map_err(failure)?.to_vec())
                } else {
                    Err(Failure::BadInput("Only BAM has encoded frame spans".into()))
                }
            }
            Op::Bytes | Op::Encode => match d {
                Document::Frm(d) => Ok(d.original().to_vec()),
                Document::FrmSet(d) => frm::encode(&d.animation().map_err(failure)?).map_err(failure),
                Document::Pal(d) => d.encode().map_err(failure),
                Document::Png(d) => Ok(d.original().to_vec()),
                Document::Bam(d) => Ok(d.unchanged_bytes().to_vec()),
                Document::Bmp(d) => Ok(d.unchanged_bytes().to_vec()),
                Document::Edited(a) => frm::encode(a).map_err(failure),
            },
            Op::Offset { index, x, y } => {
                if let Document::Bam(b) = d {
                    b.set_offset(index, x, y).map_err(failure)?;
                    return d.metadata(h);
                }
                if matches!(d, Document::Bmp(_)) {
                    return Err(Failure::BadInput("BMP has no stored frame offsets".into()));
                }
                let mut a = d.animation().map_err(failure)?;
                let frame = a
                    .frames
                    .get_mut(index)
                    .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
                frame.offset_x = x;
                frame.offset_y = y;
                frm::encode(&a).map_err(failure)?;
                *d = Document::Edited(a);
                d.metadata(h)
            }
            Op::Fps { fps } => {
                if matches!(d, Document::Bam(_) | Document::Bmp(_)) {
                    return Err(Failure::BadInput("This image format has no stored frame rate".into()));
                }
                let mut a = d.animation().map_err(failure)?;
                a.fps = fps;
                frm::encode(&a).map_err(failure)?;
                *d = Document::Edited(a);
                d.metadata(h)
            }
            Op::Split => {
                let parts = frm::split(&d.animation().map_err(failure)?).map_err(failure)?;
                let mut result = Vec::new();
                for a in parts {
                    let bytes = self.insert(Document::Edited(a))?;
                    result.push(parse::<Value>(&bytes)?);
                }
                json_bytes(&result)
            }
            Op::Combine { .. } | Op::BamCombine { .. } | Op::BamSplit { .. } => {
                Err(Failure::BadInput("Invalid combine operation".into()))
            }
        }
    }
    pub(super) fn frames(&mut self, h: u32, indices: &[u8], known: u32) -> Result<Rc<Vec<u8>>, Failure> {
        if let Some(cached) = self.frame_packets.get(&h)
            && matches!(&cached.indices, Selection::Selected(selected) if selected == indices)
            && cached.revision == known
        {
            return Ok(Rc::clone(&cached.packet));
        }
        let packet = Rc::new(self.decode_frames(h, indices, known)?);
        self.frame_packets.insert(
            h,
            CachedFrames {
                indices: Selection::Selected(indices.to_vec()),
                revision: known,
                packet: Rc::clone(&packet),
            },
        );
        Ok(packet)
    }
    pub(super) fn source_frames(&mut self, h: u32) -> Result<Rc<Vec<u8>>, Failure> {
        if let Some(cached) = self.frame_packets.get(&h)
            && matches!(cached.indices, Selection::Source)
        {
            return Ok(Rc::clone(&cached.packet));
        }
        let Document::Edited(animation) = self.documents.get(&h).ok_or(Failure::BadHandle(h))? else {
            return Err(Failure::BadInput("Source packet requires a composed image".into()));
        };
        let indices = (0..animation.frames.len())
            .map(|i| u32::try_from(i).map_err(|_| failure(Error::TooLarge)))
            .collect::<Result<Vec<_>, _>>()?;
        let packet = Rc::new(Self::edited_frames(animation, &indices, 0)?);
        self.frame_packets.insert(
            h,
            CachedFrames {
                indices: Selection::Source,
                revision: 0,
                packet: Rc::clone(&packet),
            },
        );
        Ok(packet)
    }
    fn decode_frames(&mut self, h: u32, indices: &[u8], known: u32) -> Result<Vec<u8>, Failure> {
        if !indices.len().is_multiple_of(4) {
            return Err(Failure::BadInput("Image frame indices require u32 words".into()));
        }
        let d = self.documents.get_mut(&h).ok_or(Failure::BadHandle(h))?;
        let requested = indices
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect::<Vec<_>>();
        if matches!(d, Document::Frm(_) | Document::FrmSet(_)) {
            return d.table_frames(&requested, known);
        }
        if let Document::Bam(b) = d {
            return Self::bam_frames(b, &requested, known);
        }
        Self::decoded_frames(d, &requested, known)
    }
    fn edited_frames(animation: &Animation, requested: &[u32], known: u32) -> Result<Vec<u8>, Failure> {
        let mut budget = 1056_usize;
        batch_budget(
            &mut budget,
            requested
                .len()
                .checked_mul(packet::RECORD)
                .ok_or_else(|| failure(Error::TooLarge))?,
        )?;
        let frames = requested
            .iter()
            .map(|&index| {
                let local = usize::try_from(index).map_err(|_| failure(Error::TooLarge))?;
                let frame = animation
                    .frames
                    .get(local)
                    .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
                batch_budget(&mut budget, frame.pixels.len())?;
                Ok(PacketFrame {
                    index,
                    width: frame.width,
                    height: frame.height,
                    offset_x: frame.offset_x,
                    offset_y: frame.offset_y,
                    pixels: &frame.pixels,
                    model: animation.model,
                    anchor_x2: frame.offset_x.checked_mul(2).ok_or_else(|| failure(Error::TooLarge))?,
                    anchor_y: frame.offset_y,
                    readable: true,
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        packet::pack(
            &frames,
            animation.palette.as_ref(),
            u32::from(animation.palette.is_some()),
            known,
        )
        .map_err(failure)
    }
    fn bam_frames(b: &mut Bam, requested: &[u32], known: u32) -> Result<Vec<u8>, Failure> {
        Self::bam_packet(b, requested, known, false)
    }
    fn bam_packet(b: &mut Bam, requested: &[u32], known: u32, original: bool) -> Result<Vec<u8>, Failure> {
        let share_raw = original && b.disjoint_raw_payloads();
        let mut budget = packet::HEADER + if known == 1 { 0 } else { 1024 };
        batch_budget(
            &mut budget,
            requested
                .len()
                .checked_mul(packet::RECORD)
                .ok_or_else(|| failure(Error::TooLarge))?,
        )?;
        if original {
            batch_budget(&mut budget, b.unchanged_bytes().len())?;
            batch_budget(&mut budget, 8)?;
        }
        let mut frames = Vec::with_capacity(requested.len());
        let mut lengths = Vec::with_capacity(requested.len());
        for &index in requested {
            let f = b
                .frames
                .get(usize::try_from(index).map_err(|_| failure(Error::TooLarge))?)
                .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
            let length = if f.readable && !share_raw {
                image_core::pixel_count(f.width, f.height).map_err(failure)?
            } else {
                0
            };
            batch_budget(&mut budget, length)?;
            lengths.push(length);
            frames.push(PacketFrame {
                index,
                width: f.width,
                height: f.height,
                offset_x: f.offset_x,
                offset_y: f.offset_y,
                anchor_x2: f.offset_x * 2,
                anchor_y: f.offset_y,
                readable: f.readable,
                model: ColourModel::Indexed,
                pixels: &[],
            });
        }
        let palette = b.palette;
        let mut out = packet::pack_decoded(&frames, &lengths, Some(&palette), 1, known, |index, span| {
            usize::try_from(index).is_ok_and(|i| share_raw || b.decode_into_diagnosed(i, span).is_ok())
        })
        .map_err(failure)?;
        if original {
            let metadata = bam_open_packet(0, b)?;
            let start = out.len();
            let source = b.unchanged_bytes();
            let mut size = start;
            batch_budget(&mut size, source.len())?;
            batch_budget(&mut size, 8)?;
            batch_budget(&mut size, metadata.len())?;
            batch_budget(&mut size, 4)?;
            out.reserve_exact(size - start);
            out.extend(source);
            for (i, &index) in requested.iter().enumerate() {
                let f = &b.frames[usize::try_from(index).map_err(|_| failure(Error::TooLarge))?];
                if share_raw && f.readable {
                    let offset = start.checked_add(f.start).ok_or_else(|| failure(Error::TooLarge))?;
                    let length = image_core::pixel_count(f.width, f.height).map_err(failure)?;
                    let at = packet::HEADER + i * packet::RECORD;
                    out[at + 32..at + 36].copy_from_slice(
                        &u32::try_from(offset)
                            .map_err(|_| failure(Error::TooLarge))?
                            .to_le_bytes(),
                    );
                    out[at + 36..at + 40].copy_from_slice(
                        &u32::try_from(length)
                            .map_err(|_| failure(Error::TooLarge))?
                            .to_le_bytes(),
                    );
                }
            }
            for n in [start, source.len()] {
                out.extend(u32::try_from(n).map_err(|_| failure(Error::TooLarge))?.to_le_bytes());
            }
            let metadata_at = out.len();
            out.extend(metadata);
            out.extend(
                u32::try_from(metadata_at)
                    .map_err(|_| failure(Error::TooLarge))?
                    .to_le_bytes(),
            );
            out[28..32].copy_from_slice(&u32::try_from(size).map_err(|_| failure(Error::TooLarge))?.to_le_bytes());
        }
        Ok(out)
    }
    #[inline(never)]
    fn decoded_frames(d: &mut Document, requested: &[u32], known: u32) -> Result<Vec<u8>, Failure> {
        if let Document::Pal(d) = d {
            return packet::pack(&[], d.palette(), u32::from(d.palette().is_some()), known).map_err(failure);
        }
        let mut budget = 1056_usize;
        batch_budget(
            &mut budget,
            requested
                .len()
                .checked_mul(packet::RECORD)
                .ok_or_else(|| failure(Error::TooLarge))?,
        )?;
        for &i in requested {
            let index = usize::try_from(i).map_err(|_| failure(Error::TooLarge))?;
            let size = match d {
                Document::Frm(d) => d
                    .frames
                    .get(index)
                    .map_or(0, |f| if f.readable { f.data.len() } else { 0 }),
                Document::FrmSet(d) => d
                    .frames
                    .get(index)
                    .map_or(0, |(source, i)| source.frames[*i].data.len()),
                Document::Edited(a) => a.frames.get(index).map_or(0, |f| f.pixels.len()),
                Document::Png(p) => image_core::pixel_count(p.width, p.height)
                    .map_err(failure)?
                    .checked_mul(p.model.map_or(0, ColourModel::stride))
                    .ok_or_else(|| failure(Error::TooLarge))?,
                Document::Bam(b) => b
                    .frames
                    .get(index)
                    .map(|f| {
                        if f.readable {
                            image_core::pixel_count(f.width, f.height)
                        } else {
                            Ok(0)
                        }
                    })
                    .transpose()
                    .map_err(failure)?
                    .unwrap_or(0),
                Document::Bmp(b) => {
                    if b.readable() {
                        image_core::pixel_count(b.width, b.height)
                            .map_err(failure)?
                            .checked_mul(4)
                            .ok_or_else(|| failure(Error::TooLarge))?
                    } else {
                        0
                    }
                }
                Document::Pal(_) => 0,
            };
            batch_budget(&mut budget, size)?;
        }
        let mut selected = Vec::new();
        let mut anchors = Vec::new();
        let (model, palette) = match d {
            Document::Bam(b) => {
                return Self::bam_frames(b, requested, known);
            }
            Document::Bmp(b) => {
                for &i in requested {
                    if i != 0 {
                        return Err(Failure::BadInput("BMP has one frame".into()));
                    }
                    let decoded = b.decode();
                    let readable = decoded.is_ok();
                    selected.push(decoded.unwrap_or_else(|_| Frame {
                        width: b.width,
                        height: b.height,
                        offset_x: 0,
                        offset_y: 0,
                        pixels: Vec::new(),
                    }));
                    anchors.push(((0, 0), readable));
                }
                (ColourModel::Rgba, b.palette)
            }
            Document::Frm(_) | Document::FrmSet(_) => return d.table_frames(requested, known),
            Document::Edited(a) => {
                for &i in requested {
                    let index = usize::try_from(i).map_err(|_| failure(Error::TooLarge))?;
                    let f = a
                        .frames
                        .get(index)
                        .ok_or_else(|| Failure::BadInput("Frame index outside table".into()))?;
                    let direction = a.sequences.iter().position(|s| s.contains(&index)).unwrap_or(0);
                    anchors.push((
                        (
                            i32::try_from(f.width).map_err(|_| failure(Error::TooLarge))?
                                - 2 * i32::from(a.direction_x[direction.min(5)]),
                            i32::try_from(f.height).map_err(|_| failure(Error::TooLarge))?
                                - 1
                                - i32::from(a.direction_y[direction.min(5)]),
                        ),
                        true,
                    ));
                    selected.push(f.clone());
                }
                (a.model, a.palette)
            }
            Document::Png(p) => {
                let decoded = p.decode().map_err(failure)?;
                for &i in requested {
                    if i != 0 {
                        return Err(Failure::BadInput("PNG has one default frame".into()));
                    }
                    selected.push(decoded.frame.clone());
                    anchors.push(((0, 0), true));
                }
                (decoded.model, decoded.palette)
            }
            Document::Pal(_) => return Err(Failure::BadInput("Palette has no frames".into())),
        };
        let frames = selected
            .iter()
            .zip(requested)
            .zip(&anchors)
            .map(|((frame, &index), &(anchor, readable))| PacketFrame {
                index,
                model,
                anchor_x2: anchor.0,
                anchor_y: anchor.1,
                readable,
                ..PacketFrame::from(frame)
            })
            .collect::<Vec<_>>();
        packet::pack(&frames, palette.as_ref(), u32::from(palette.is_some()), known).map_err(failure)
    }
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WireFrame {
    width: u32,
    height: u32,
    offset_x: i32,
    offset_y: i32,
    start: usize,
    length: usize,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Encode {
    format: String,
    model: ColourModel,
    frames: Vec<WireFrame>,
    #[serde(default)]
    sequences: Vec<Vec<usize>>,
    #[serde(default)]
    fps: u16,
    #[serde(default)]
    action_frame: u16,
    #[serde(default)]
    direction_x: [i16; 6],
    #[serde(default)]
    direction_y: [i16; 6],
    palette: Option<usize>,
    manifest: Option<Manifest>,
    original: Option<usize>,
    source_handle: Option<u32>,
    #[serde(default)]
    transparent_index: u8,
    #[serde(default)]
    rle: Vec<bool>,
    colors: Option<[u8; 7]>,
    base_page: Option<u32>,
    source_blocks: Option<Vec<Vec<image_ie::bam_v2::Block>>>,
    retained_frames: Option<Vec<bool>>,
    indices: Option<Vec<usize>>,
}
fn model(bytes: &[u8], options: &mut Encode) -> Result<Animation, Failure> {
    let result = model_payload(bytes, options)?;
    result.validate().map_err(failure)?;
    Ok(result)
}
pub(super) fn model_payload(bytes: &[u8], o: &mut Encode) -> Result<Animation, Failure> {
    let mut allocated = 0_usize;
    for frame in &o.frames {
        image_core::pixel_count(frame.width, frame.height).map_err(failure)?;
        allocated = allocated
            .checked_add(frame.length)
            .filter(|&n| n <= image_core::MAX_INFLATED_BYTES)
            .ok_or_else(|| failure(Error::TooLarge))?;
    }
    let palette = if let Some(start) = o.palette {
        let end = start.checked_add(1024).ok_or_else(|| failure(Error::TooLarge))?;
        let source = bytes
            .get(start..end)
            .ok_or_else(|| Failure::BadInput("Palette range outside input".into()))?;
        let mut p: Palette = [[0; 4]; 256];
        for (c, b) in p.iter_mut().zip(source.as_chunks::<4>().0) {
            *c = *b;
        }
        Some(p)
    } else {
        None
    };
    let frames = o
        .frames
        .iter()
        .map(|f| {
            let end = f.start.checked_add(f.length).ok_or_else(|| failure(Error::TooLarge))?;
            let pixels = bytes
                .get(f.start..end)
                .ok_or_else(|| Failure::BadInput("Pixel range outside input".into()))?
                .to_vec();
            Ok(Frame {
                width: f.width,
                height: f.height,
                offset_x: f.offset_x,
                offset_y: f.offset_y,
                pixels,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let a = Animation {
        model: o.model,
        palette,
        frames,
        sequences: std::mem::take(&mut o.sequences),
        fps: o.fps,
        action_frame: o.action_frame,
        direction_x: o.direction_x,
        direction_y: o.direction_y,
    };
    Ok(a)
}
fn encode(bytes: &[u8], mut extra: Encode) -> Result<Vec<u8>, Failure> {
    if let Some(result) = ie::special(bytes, &mut extra) {
        return result;
    }
    match extra.format.as_str() {
        "bmp-palette" => {
            let Ok(bmp) = Bmp::open(bytes.to_vec()) else {
                return Ok(Vec::new());
            };
            return Ok(bmp.palette.map_or_else(Vec::new, |palette| {
                palette
                    .into_iter()
                    .take(bmp.palette_len)
                    .flat_map(|[r, g, b, _]| [r, g, b, 255])
                    .collect()
            }));
        }
        "bamc-header" => {
            return Ok(u32::try_from(image_ie::bamc::declared_size(bytes).map_err(failure)?)
                .map_err(|_| failure(Error::TooLarge))?
                .to_le_bytes()
                .to_vec());
        }
        "bamc-wrapper" => return image_ie::bamc::encode(bytes).map_err(failure),
        "bamc-inner" => return image_ie::bamc::decode(bytes).map_err(failure),
        "gradients" => {
            return Ok(image_ie::colours::gradients(bytes)
                .map_err(failure)?
                .into_iter()
                .flatten()
                .flatten()
                .collect());
        }
        "creature-colours" => {
            if bytes.len() < 1024 || !(bytes.len() - 1024).is_multiple_of(48) {
                return Err(Failure::BadInput(
                    "Creature palette input requires 1024 bytes and complete gradient rows".into(),
                ));
            }
            let palette: Palette = std::array::from_fn(|i| std::array::from_fn(|c| bytes[i * 4 + c]));
            let gradients: Vec<image_ie::colours::Gradient> = bytes[1024..]
                .as_chunks::<48>()
                .0
                .iter()
                .map(|row| std::array::from_fn(|i| std::array::from_fn(|c| row[i * 4 + c])))
                .collect();
            return Ok(image_ie::colours::apply(
                &palette,
                &gradients,
                &extra
                    .colors
                    .ok_or_else(|| Failure::BadInput("Missing creature colours".into()))?,
            )
            .into_iter()
            .flatten()
            .collect());
        }
        _ => {}
    }
    let a = if matches!(extra.format.as_str(), "bam" | "bamc") && extra.original.is_some() {
        model_payload(bytes, &mut extra)?
    } else {
        model(bytes, &mut extra)?
    };
    match extra.format.as_str() {
        "bam" | "bamc" => {
            let source = extra
                .original
                .map(|start| {
                    bytes
                        .get(start..)
                        .ok_or_else(|| Failure::BadInput("BAM source outside input".into()))
                        .and_then(|b| Bam::open(b.to_vec()).map_err(failure))
                })
                .transpose()?;
            encode_bam(&a, &extra, source.as_ref())
        }
        "bmp" => image_ie::bmp::encode(
            a.frames
                .first()
                .ok_or_else(|| Failure::BadInput("BMP requires a frame".into()))?,
        )
        .map_err(failure),
        "frm" => frm::encode(&a).map_err(failure),
        "pal" => {
            let palette = a
                .palette
                .as_ref()
                .ok_or_else(|| Failure::BadInput("PAL requires 256 colours".into()))?;
            if let Some(start) = extra.original {
                let source = bytes
                    .get(start..)
                    .ok_or_else(|| Failure::BadInput("PAL source outside input".into()))?;
                let mut doc = Pal::open(source.to_vec(), true).map_err(failure)?;
                if doc.palette() != Some(palette) {
                    doc.replace(*palette);
                }
                doc.encode().map_err(failure)
            } else {
                Ok(image_fallout::pal::projection(palette).to_vec())
            }
        }
        "png" => {
            let f = a
                .frames
                .first()
                .ok_or_else(|| Failure::BadInput("PNG requires a frame".into()))?;
            image_core::png::encode(f, a.model, a.palette.as_ref()).map_err(failure)
        }
        "apng" => image_core::png::encode_apng(&a.frames, a.model, a.palette.as_ref(), a.fps).map_err(failure),
        "directory" => {
            let manifest = extra
                .manifest
                .as_ref()
                .ok_or_else(|| Failure::BadInput("Directory export requires a manifest".into()))?;
            let facings = manifest.sequences.iter().map(|s| s.facing.clone()).collect::<Vec<_>>();
            let files = interchange::export_directory(&a, &manifest.meta, &facings).map_err(failure)?;
            interchange::pack_files(&files).map_err(failure)
        }
        _ => Err(Failure::BadInput("Unknown image output format".into())),
    }
}
fn encode_bam(a: &Animation, options: &Encode, source: Option<&Bam>) -> Result<Vec<u8>, Failure> {
    if !matches!(options.format.as_str(), "bam" | "bamc") {
        return Err(Failure::BadInput("BAM source requires a BAM output format".into()));
    }
    let compressed = options.format == "bamc";
    if let Some(source) = source
        && source.transparent == options.transparent_index
        && source.frames.iter().map(|f| f.rle).eq(options.rle.iter().copied())
        && source.matches(a)
    {
        return if source.compressed() == compressed {
            Ok(source.unchanged_bytes().to_vec())
        } else if compressed {
            image_ie::bamc::encode(source.bytes()).map_err(failure)
        } else {
            Ok(source.bytes().to_vec())
        };
    }
    let encoded = image_ie::bam::encode(a, options.transparent_index, &options.rle).map_err(failure)?;
    if compressed {
        image_ie::bamc::encode(&encoded).map_err(failure)
    } else {
        Ok(encoded)
    }
}

#[cfg(test)]
mod retained_tests {
    use super::Images;

    #[test]
    fn repeated_frame_batches_share_core_storage() {
        let bytes = include_str!("../../image-fallout/tests/fixtures/aliased-tail.frm.hex")
            .split_whitespace()
            .flat_map(|word| {
                (0..word.len())
                    .step_by(2)
                    .map(move |i| u8::from_str_radix(&word[i..i + 2], 16).unwrap())
            })
            .collect();
        let mut images = Images::default();
        images.open_owned(bytes, 1).unwrap();
        let handle = images.next;
        let first = images.frames(handle, &0_u32.to_le_bytes(), 0).unwrap();
        let second = images.frames(handle, &0_u32.to_le_bytes(), 0).unwrap();
        assert_eq!(first.as_ptr(), second.as_ptr());
        let revised = images.frames(handle, &0_u32.to_le_bytes(), 1).unwrap();
        assert_ne!(first.as_ptr(), revised.as_ptr());
        images.free(handle).unwrap();
        assert!(images.frame_packets.is_empty());
        assert!(images.frames(handle, &0_u32.to_le_bytes(), 0).is_err());
    }
}
