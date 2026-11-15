use crate::{Result, files};
use image_core::{
    Animation, ColourModel, Diagnostic, Frame,
    interchange::{self, Meta},
};
use image_fallout::{frm, pal};
use image_ie::{animation_directions, animation_document::MemberDocument, bam_v2, bmp, pvrz};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug)]
pub(crate) struct Asset {
    pub animation: Animation,
    pub meta: Meta,
    pub diagnostics: Vec<Diagnostic>,
    pub facings: Vec<String>,
}

pub(crate) fn fallout_palette() -> Result<image_core::Palette> {
    pal::Pal::open(pal::DEFAULT_BYTES.to_vec(), false)?
        .palette()
        .copied()
        .ok_or_else(|| "missing Fallout palette".into())
}

impl Asset {
    pub fn from_game(root: &Path, name: &str) -> Result<Self> {
        if crate::fallout::is_frame(name) {
            let game = crate::fallout::FalloutGame::open(root)?;
            return Self::from_bytes(game.read(name)?, &BTreeMap::new());
        }
        let file = Path::new(name);
        if !file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("bam")) {
            return Err("game resources must name an FRM, FR0-FR5 or BAM".into());
        }
        let resref = file
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("BAM resource needs a name")?;
        let session = session_ie::Session::open(root)?;
        let bytes = session.read(resref, "bam")?;
        let mut pages = BTreeMap::new();
        if bytes.starts_with(b"BAM V2  ") {
            for page in bam_v2::BamV2::open(bytes.clone())?.required_pages(None) {
                let name = format!("MOS{page:04}");
                pages.insert(format!("{name}.PVRZ"), session.read(&name, "pvrz")?);
            }
        }
        Self::from_bytes(bytes, &pages)
    }

    pub fn from_bytes(bytes: Vec<u8>, resources: &BTreeMap<String, Vec<u8>>) -> Result<Self> {
        if bytes.starts_with(&4_u32.to_be_bytes()) {
            let source = frm::Frm::open(bytes)?;
            let mut animation = source.animation()?;
            animation.palette = Some(fallout_palette()?);
            let meta = Meta {
                source_format: "frm".into(),
                fps: Some(animation.fps),
                action_frame: Some(animation.action_frame),
                direction_layout: Some("frm6".into()),
                frm_version: Some(4),
                dir_offsets_x: Some(animation.direction_x.to_vec()),
                dir_offsets_y: Some(animation.direction_y.to_vec()),
                ..Meta::default()
            };
            return Ok(Self {
                animation,
                meta,
                diagnostics: source.diagnostics,
                facings: frm::FACINGS.map(String::from).to_vec(),
            });
        }
        if bytes.starts_with(b"BAM") {
            let document = MemberDocument::open(bytes, resources)?;
            let animation = document.animation()?;
            let tables = document.tables()?;
            let layout = match animation_directions::interpret(&tables.sequences, tables.frame_count) {
                Some(analysis) if analysis.detected && analysis.scheme == "ie8" => "ie8",
                Some(analysis) if analysis.detected && analysis.scheme == "ie9" => "ie9",
                _ => "non-directional",
            };
            let (format, diagnostics) = match &document {
                MemberDocument::Indexed(source) => (
                    if source.compressed() { "bamc" } else { "bam" },
                    source.diagnostics.clone(),
                ),
                MemberDocument::Rgba { source, .. } => ("bamv2", source.diagnostics.clone()),
            };
            let meta = Meta {
                source_format: format.into(),
                fps: Some(15),
                direction_layout: Some(layout.into()),
                transparent_index: (animation.model == ColourModel::Indexed).then(|| document.transparent()),
                ..Meta::default()
            };
            let facings = vec!["none".into(); animation.sequences.len()];
            return Ok(Self {
                animation,
                meta,
                diagnostics,
                facings,
            });
        }
        Err("unrecognized animation format (expected FRM or BAM)".into())
    }

    pub fn open(path: &Path) -> Result<Self> {
        if path.is_dir() {
            let files = files::load(path)?;
            let (animation, manifest) = interchange::import_directory(&files)?;
            return Ok(Self {
                animation,
                meta: manifest.meta,
                diagnostics: Vec::new(),
                facings: manifest.sequences.into_iter().map(|s| s.facing).collect(),
            });
        }
        let bytes = files::read(path)?;
        let pages = read_pages(path, &bytes)?;
        Self::from_bytes(bytes, &pages)
    }

    pub fn export(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(interchange::export_directory(
            &self.animation,
            &self.meta,
            &self.facings,
        )?)
    }

    pub fn info(&self) -> Value {
        json!({"format": self.meta.source_format,
            "frames": self.animation.frames.iter().map(|f| json!({"width": f.width, "height": f.height, "offsetX": f.offset_x, "offsetY": f.offset_y})).collect::<Vec<_>>(),
            "cycles": self.animation.sequences,
            "palette": self.animation.palette.filter(|_| self.animation.model == ColourModel::Indexed).map(|p| p.to_vec()),
            "meta": self.meta,
            "diagnostics": self.diagnostics.iter().map(|d| json!({"code": d.code, "frame": d.frame, "message": d.message})).collect::<Vec<_>>()})
    }
}

fn read_pages(path: &Path, bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut pages = BTreeMap::new();
    if bytes.starts_with(b"BAM V2  ") {
        let source = bam_v2::BamV2::open(bytes.to_vec())?;
        let parent = path.parent().unwrap_or(Path::new("."));
        let entries = std::fs::read_dir(parent)?.collect::<std::io::Result<Vec<_>>>()?;
        for page in source.required_pages(None) {
            let name = format!("MOS{page:04}.PVRZ");
            let entry = entries
                .iter()
                .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&name))
                .ok_or_else(|| format!("missing PVRZ page {name}"))?;
            pages.insert(name, files::read(&entry.path())?);
        }
    }
    Ok(pages)
}

pub(crate) fn import_onto(source: &Asset, output: &Path) -> Result<(Vec<String>, bool)> {
    let bytes = files::read(output)?;
    if !bytes.starts_with(b"BAM V2  ") {
        return Err("existing import target must be BAM v2".into());
    }
    let pages = read_pages(output, &bytes)?;
    let document = MemberDocument::open(bytes, &pages)?;
    let base = document
        .pages()
        .and_then(|pages| pages.keys().next_back().copied())
        .map_or(Some(0), |page| page.checked_add(1))
        .ok_or("texture page allocation overflow")?;
    let result = document.write(
        Some(&rgba(source)?),
        Some(&bam_v2::WriteOptions {
            base_page: Some(base),
            ..Default::default()
        }),
    )?;
    let parent = output.parent().unwrap_or(Path::new("."));
    let mut written = Vec::new();
    let lossy = result
        .pages
        .iter()
        .any(|(page, bytes)| pages.get(&format!("MOS{page:04}.PVRZ")) != Some(bytes));
    // All collisions are checked before replacing the BAM. Original pages stay verbatim.
    for (page, bytes) in &result.pages {
        let name = format!("MOS{page:04}.PVRZ");
        if pages.get(&name) == Some(bytes) {
            continue;
        }
        if parent.join(&name).exists() {
            return Err(format!("output already exists: {name}").into());
        }
    }
    for (page, bytes) in &result.pages {
        let name = format!("MOS{page:04}.PVRZ");
        if pages.get(&name) == Some(bytes) {
            continue;
        }
        let path = parent.join(name);
        files::create(&path, bytes)?;
        written.push(path.to_string_lossy().into_owned());
    }
    std::fs::write(output, result.bam)?;
    written.push(output.to_string_lossy().into_owned());
    Ok((written, lossy))
}

pub(crate) fn inspect(path: &Path) -> Result<Value> {
    if path.is_dir() && path.join("set.json").is_file() {
        let manifest = image_core::set_manifest::read(&serde_json::from_slice(&files::read(&path.join("set.json"))?)?)?;
        let mut members = Vec::new();
        let mut diagnostics = Vec::new();
        for member in manifest.members {
            files::safe(&member.directory)?;
            let source = Asset::open(&path.join(&member.directory))?;
            for diagnostic in &source.diagnostics {
                diagnostics.push(json!({"member":member.resref,"code":diagnostic.code,"frame":diagnostic.frame,"message":diagnostic.message}));
            }
            members.push(json!({"resref":member.resref,"armour":member.armour,"animation":source.info()}));
        }
        return Ok(json!({"format":"set","members":members,"diagnostics":diagnostics}));
    }
    let bytes = if path.is_file() { files::read(path)? } else { Vec::new() };
    if bytes.starts_with(b"BM") {
        let source = bmp::Bmp::open(bytes)?;
        let frame = source.decode()?;
        return Ok(single("bmp", Some(frame), source.palette, &source.diagnostics));
    }
    if bytes.starts_with(&image_core::png::SIGNATURE) {
        let source = image_core::png::Png::open(bytes)?;
        let decoded = source.decode()?;
        return Ok(single("png", Some(decoded.frame), decoded.palette, &source.diagnostics));
    }
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pal")) {
        let source = pal::Pal::open(bytes, true)?;
        return Ok(single("pal", None, source.palette().copied(), &source.diagnostics));
    }
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pvrz")) {
        let source = pvrz::Pvrz::open(bytes)?;
        let texture = source.decode()?;
        return Ok(single(
            "pvrz",
            Some(Frame {
                width: texture.width,
                height: texture.height,
                offset_x: 0,
                offset_y: 0,
                pixels: texture.rgba,
            }),
            None,
            &source.diagnostics,
        ));
    }
    Ok(Asset::open(path)?.info())
}

fn single(
    format: &str,
    frame: Option<Frame>,
    palette: Option<image_core::Palette>,
    diagnostics: &[Diagnostic],
) -> Value {
    json!({"format": format, "frames": frame.map(|f| vec![json!({"width": f.width,"height":f.height,"offsetX":0,"offsetY":0})]).unwrap_or_default(), "cycles": [],
        "palette": palette.map(|p| p.to_vec()), "diagnostics": diagnostics.iter().map(|d| json!({"code":d.code,"frame":d.frame,"message":d.message})).collect::<Vec<_>>()})
}

pub(crate) fn encode(asset: &Asset, format: &str, output: &Path) -> Result<Vec<String>> {
    encode_at(asset, format, output, 0)
}

pub(crate) fn encode_at(asset: &Asset, format: &str, output: &Path, base_page: u32) -> Result<Vec<String>> {
    let a = &asset.animation;
    let mut artifacts = BTreeMap::new();
    let name = output
        .file_name()
        .ok_or("output needs a file name")?
        .to_str()
        .ok_or("output name must be UTF-8")?;
    if matches!(format, "frm" | "fr0-fr5") && asset.meta.transparent_index.unwrap_or(0) != 0 {
        return Err(
            "FRM requires transparency at index zero; palette remapping is unavailable in the native core".into(),
        );
    }
    match format {
        "frm" => {
            artifacts.insert(name.to_owned(), frm::encode(a)?);
        }
        "fr0-fr5" => {
            for (d, part) in frm::split(a)?.iter().enumerate() {
                artifacts.insert(format!("{name}.fr{d}"), frm::encode(part)?);
            }
        }
        "bam" | "bamc" => {
            if a.model != ColourModel::Indexed {
                return Err("BAM v1 requires indexed PNGs; conversion from RGBA needs quantization".into());
            }
            let bam = image_ie::bam::encode(
                a,
                asset.meta.transparent_index.unwrap_or(0),
                &vec![true; a.frames.len()],
            )?;
            artifacts.insert(
                name.to_owned(),
                if format == "bamc" {
                    image_ie::bamc::encode(&bam)?
                } else {
                    bam
                },
            );
        }
        "bamv2" => {
            let a = rgba(asset)?;
            let result = bam_v2::encode(
                &a,
                bam_v2::WriteOptions {
                    base_page: Some(base_page),
                    source_blocks: None,
                    retained_frames: None,
                },
            )?;
            artifacts.insert(name.to_owned(), result.bam);
            for (page, bytes) in result.pages {
                let page_name = format!("MOS{page:04}.PVRZ");
                if page_name.eq_ignore_ascii_case(name) {
                    return Err("BAM output name conflicts with texture page name".into());
                }
                artifacts.insert(page_name, bytes);
            }
        }
        _ => return Err(format!("unknown target format: {format}").into()),
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for name in artifacts.keys() {
        files::safe(name)?;
        if parent.join(name).exists() {
            return Err(format!("output already exists: {name}").into());
        }
    }
    let mut written = Vec::new();
    for (name, bytes) in artifacts {
        let path = parent.join(name);
        files::create(&path, &bytes)?;
        written.push(path.to_string_lossy().into_owned());
    }
    Ok(written)
}

pub(crate) fn rgba(asset: &Asset) -> Result<Animation> {
    let mut a = asset.animation.clone();
    if a.model == ColourModel::Indexed {
        let palette = a.palette.ok_or("indexed animation has no palette")?;
        let transparent = asset.meta.transparent_index.unwrap_or(0);
        for f in &mut a.frames {
            f.pixels = f
                .pixels
                .iter()
                .flat_map(|&i| {
                    if i == transparent {
                        [0; 4]
                    } else {
                        palette[usize::from(i)]
                    }
                })
                .collect();
        }
        a.model = ColourModel::Rgba;
        a.palette = None;
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rgba_keeps_palette_alpha_and_clears_the_transparent_slot() -> Result<()> {
        let mut palette = [[0, 0, 0, 255]; 256];
        palette[1] = [10, 20, 30, 128];
        palette[7] = [0, 255, 0, 255];
        let source = Asset {
            animation: Animation {
                palette: Some(palette),
                frames: vec![Frame {
                    width: 2,
                    height: 1,
                    offset_x: 0,
                    offset_y: 0,
                    pixels: vec![1, 7],
                }],
                sequences: vec![vec![0]],
                ..Animation::default()
            },
            meta: Meta {
                transparent_index: Some(7),
                ..Meta::default()
            },
            diagnostics: Vec::new(),
            facings: Vec::new(),
        };
        let converted = rgba(&source)?;
        assert_eq!(converted.frames[0].pixels, [10, 20, 30, 128, 0, 0, 0, 0]);
        Ok(())
    }
}
