//! Image handle ownership and byte transport at the raw module boundary.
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
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug)]
enum Document {
    Frm(Rc<Frm>),
    FrmSet(FrmSet),
    Pal(Pal),
    Png(Png),
    Edited(Animation),
}
#[derive(Debug, Default)]
pub(super) struct Images {
    next: u32,
    documents: BTreeMap<u32, Document>,
    manifests: BTreeMap<u32, Manifest>,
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
                    Self::Pal(_) | Self::Png(_) | Self::Edited(_) => {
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
    Bytes,
    Encode,
    Metadata,
    Offset { index: usize, x: i32, y: i32 },
    Fps { fps: u16 },
    Split,
    Combine { handles: [Option<u32>; 6] },
}
impl Images {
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
            5 => Document::Pal(Pal::open(image_fallout::pal::DEFAULT_BYTES.to_vec(), false).map_err(failure)?),
            _ => return Err(Failure::BadInput("Unknown image format".into())),
        };
        self.insert_with(d, packed)
    }
    pub(super) fn free(&mut self, h: u32) -> Result<Vec<u8>, Failure> {
        self.documents.remove(&h).ok_or(Failure::BadHandle(h))?;
        self.manifests.remove(&h);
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
        let (animation, _, _) = model(bytes, options)?;
        self.insert(Document::Edited(animation))
    }
    pub(super) fn call(&mut self, h: u32, options: &[u8]) -> Result<Vec<u8>, Failure> {
        let op: Op = parse(options)?;
        if let Op::Combine { handles } = op {
            let mut sources = std::array::from_fn(|_| None);
            let mut table_only = true;
            for (i, h) in handles.iter().enumerate() {
                if let Some(h) = h {
                    match self.documents.get(h).ok_or(Failure::BadHandle(*h))? {
                        Document::Frm(d) => sources[i] = Some(Rc::clone(d)),
                        Document::FrmSet(_) | Document::Pal(_) | Document::Png(_) | Document::Edited(_) => {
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
            Op::Metadata => d.metadata(h),
            Op::Bytes | Op::Encode => match d {
                Document::Frm(d) => Ok(d.original().to_vec()),
                Document::FrmSet(d) => frm::encode(&d.animation().map_err(failure)?).map_err(failure),
                Document::Pal(d) => d.encode().map_err(failure),
                Document::Png(d) => Ok(d.original().to_vec()),
                Document::Edited(a) => frm::encode(a).map_err(failure),
            },
            Op::Offset { index, x, y } => {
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
            Op::Combine { .. } => Err(Failure::BadInput("Invalid combine operation".into())),
        }
    }
    pub(super) fn frames(&self, h: u32, indices: &[u8], known: u32) -> Result<Vec<u8>, Failure> {
        if !indices.len().is_multiple_of(4) {
            return Err(Failure::BadInput("Image frame indices require u32 words".into()));
        }
        let d = self.documents.get(&h).ok_or(Failure::BadHandle(h))?;
        let requested = indices
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect::<Vec<_>>();
        if matches!(d, Document::Frm(_) | Document::FrmSet(_)) {
            return d.table_frames(&requested, known);
        }
        self.decoded_frames(d, &requested, known)
    }
    #[inline(never)]
    fn decoded_frames(&self, d: &Document, requested: &[u32], known: u32) -> Result<Vec<u8>, Failure> {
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
                Document::Pal(_) => 0,
            };
            batch_budget(&mut budget, size)?;
        }
        let mut selected = Vec::new();
        let mut anchors = Vec::new();
        let (model, palette) = match d {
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
struct Encode {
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
}
fn model(bytes: &[u8], options: &[u8]) -> Result<(Animation, String, Option<Manifest>), Failure> {
    let o: Encode = parse(options)?;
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
        sequences: o.sequences,
        fps: o.fps,
        action_frame: o.action_frame,
        direction_x: o.direction_x,
        direction_y: o.direction_y,
    };
    a.validate().map_err(failure)?;
    Ok((a, o.format, o.manifest))
}
pub(super) fn encode(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let (a, format, manifest) = model(bytes, options)?;
    match format.as_str() {
        "frm" => frm::encode(&a).map_err(failure),
        "pal" => {
            let palette = a
                .palette
                .as_ref()
                .ok_or_else(|| Failure::BadInput("PAL requires 256 colours".into()))?;
            let options: Encode = parse(options)?;
            if let Some(start) = options.original {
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
            let manifest = manifest.ok_or_else(|| Failure::BadInput("Directory export requires a manifest".into()))?;
            let facings = manifest.sequences.iter().map(|s| s.facing.clone()).collect::<Vec<_>>();
            let files = interchange::export_directory(&a, &manifest.meta, &facings).map_err(failure)?;
            interchange::pack_files(&files).map_err(failure)
        }
        _ => Err(Failure::BadInput("Unknown image output format".into())),
    }
}
