//! Owned PVRZ and BAM v2 artifact operations. Page lookup remains a host concern.
use super::{Encode, PacketFrame, failure, json_bytes, model, packet};
use formats_ie::store::Failure;
use image_core::{ColourModel, Diagnostic, Error, interchange};
use image_ie::{
    bam_v2::{self, BamV2},
    bc::Format,
    pvrz::{self, Pvrz, Texture},
};
use serde_json::json;
use std::collections::BTreeMap;

/// Decode directly into a retained core document. No frame pixels cross the host boundary on open.
pub(super) fn source_animation(bytes: &[u8]) -> Result<(image_core::Animation, Vec<Diagnostic>), Failure> {
    let mut files = interchange::unpack_files(bytes).map_err(failure)?;
    let source = files
        .remove("source.bam")
        .ok_or_else(|| Failure::BadInput("BAM v2 artifact has no source.bam".into()))?;
    let mut document = BamV2::open(source).map_err(failure)?;
    let mut pages = BTreeMap::new();
    let mut total = 0_usize;
    for page in document.required_pages(None) {
        let Some(bytes) = files.remove(&format!("page-{page}.pvrz")) else {
            continue;
        };
        let texture = match Pvrz::open(bytes).and_then(|p| p.decode()) {
            Ok(texture) => texture,
            Err(error) => {
                document
                    .diagnostics
                    .push(Diagnostic::new("page-data", None, error.to_string()));
                continue;
            }
        };
        let area = image_core::pixel_count(texture.width, texture.height).map_err(failure)?;
        let Some(next) = total
            .checked_add(area)
            .filter(|&n| n <= image_core::MAX_ANIMATION_PIXELS)
        else {
            document.diagnostics.push(Diagnostic::new(
                "page-limit",
                None,
                "BAM v2 pages exceed the animation limit",
            ));
            break;
        };
        total = next;
        pages.insert(page, texture);
    }
    let mut frames = Vec::new();
    for index in 0..document.frames.len() {
        let entry = &document.frames[index];
        let fallback = image_core::Frame {
            width: u32::from(entry.width),
            height: u32::from(entry.height),
            offset_x: i32::from(entry.center_x),
            offset_y: i32::from(entry.center_y),
            pixels: Vec::new(),
        };
        frames.push(document.decode(index, &pages).unwrap_or(fallback));
    }
    let mut references = 0_usize;
    let sequences = document
        .cycles
        .iter()
        .map(|cycle| {
            references = references.saturating_add(usize::from(cycle.frame_count));
            if references > image_core::MAX_INFLATED_BYTES / std::mem::size_of::<usize>() {
                return Vec::new();
            }
            (usize::from(cycle.frame_start)..usize::from(cycle.frame_start) + usize::from(cycle.frame_count)).collect()
        })
        .collect();
    if references > image_core::MAX_INFLATED_BYTES / std::mem::size_of::<usize>() {
        document.diagnostics.push(Diagnostic::new(
            "cycle-limit",
            None,
            "BAM v2 cycle references exceed the projection limit",
        ));
    }
    Ok((
        image_core::Animation {
            model: ColourModel::Rgba,
            frames,
            sequences,
            fps: 15,
            ..image_core::Animation::default()
        },
        document.diagnostics,
    ))
}

pub(super) fn special(bytes: &[u8], extra: &mut Encode) -> Option<Result<Vec<u8>, Failure>> {
    Some(match extra.format.as_str() {
        "pvrz-read" => read_pvrz(bytes),
        "pvrz" => write_pvrz(bytes, extra),
        "bamv2-tables" => tables(bytes, extra.indices.as_deref()),
        "bamv2-frames" => frames(bytes, extra.indices.as_deref().unwrap_or(&[])),
        "bamv2" => write_bam(bytes, extra),
        "bc1-read" | "bc3-read" => {
            let Some(frame) = extra.frames.first().filter(|_| extra.frames.len() == 1) else {
                return Some(Err(Failure::BadInput("BC decode requires one frame geometry".into())));
            };
            image_ie::bc::decode(
                bytes,
                frame.width,
                frame.height,
                if extra.format == "bc1-read" {
                    Format::Bc1
                } else {
                    Format::Bc3
                },
            )
            .map_err(failure)
        }
        "bc3" => write_bc3(bytes, extra),
        _ => return None,
    })
}
fn write_bc3(bytes: &[u8], extra: &mut Encode) -> Result<Vec<u8>, Failure> {
    let a = model(bytes, extra)?;
    if a.model != ColourModel::Rgba || a.frames.len() != 1 {
        return Err(failure(Error::Invalid("BC3 requires one RGBA frame".into())));
    }
    let f = &a.frames[0];
    image_ie::bc::encode_bc3(&f.pixels, f.width, f.height).map_err(failure)
}
fn write_pvrz(bytes: &[u8], extra: &mut Encode) -> Result<Vec<u8>, Failure> {
    let a = model(bytes, extra)?;
    if a.model != ColourModel::Rgba || a.frames.len() != 1 {
        return Err(failure(Error::Invalid("PVRZ requires one RGBA frame".into())));
    }
    let f = &a.frames[0];
    pvrz::encode(f.width, f.height, &f.pixels).map_err(failure)
}
fn read_pvrz(bytes: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut p = Pvrz::open(bytes.to_vec()).map_err(failure)?;
    let decoded = match p.decode() {
        Ok(t) => Some(t),
        Err(e) => {
            p.diagnostics.push(Diagnostic::new("pvrz-pixels", None, e.to_string()));
            None
        }
    };
    let mut files = BTreeMap::new();
    files.insert("metadata.json".into(), json_bytes(&json!({ "width":p.width,"height":p.height,"format":p.format.map(|f|match f { Format::Bc1=>"bc1",Format::Bc3=>"bc3" }),"diagnostics":p.diagnostics,"readable":decoded.is_some() }))?);
    files.insert("texture.rgba".into(), decoded.map_or_else(Vec::new, |t| t.rgba));
    interchange::pack_files(&files).map_err(failure)
}
fn tables(bytes: &[u8], indices: Option<&[usize]>) -> Result<Vec<u8>, Failure> {
    let d = BamV2::open(bytes.to_vec()).map_err(failure)?;
    json_bytes(
        &json!({"frames":d.frames,"cycles":d.cycles,"blocks":d.blocks,"requiredPages":d.required_pages(indices),"diagnostics":d.diagnostics}),
    )
}
fn frames(bytes: &[u8], indices: &[usize]) -> Result<Vec<u8>, Failure> {
    let mut files = interchange::unpack_files(bytes).map_err(failure)?;
    let source = files
        .remove("source.bam")
        .ok_or_else(|| Failure::BadInput("BAM v2 artifact has no source.bam".into()))?;
    let mut d = BamV2::open(source).map_err(failure)?;
    let mut pages = BTreeMap::new();
    let mut total = 0_usize;
    for page in d.required_pages(Some(indices)) {
        let Some(bytes) = files.remove(&format!("page-{page}.rgba")) else {
            continue;
        };
        if bytes.len() < 8 {
            d.diagnostics.push(Diagnostic::new(
                "page-data",
                None,
                format!("Page {page} geometry is truncated"),
            ));
            continue;
        }
        let width = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let height = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let valid = image_core::pixel_count(width, height)
            .ok()
            .filter(|&n| n.checked_mul(4) == Some(bytes.len() - 8));
        let Some(area) = valid else {
            d.diagnostics.push(Diagnostic::new(
                "page-data",
                None,
                format!("Page {page} pixels exceed their dimensions or limit"),
            ));
            continue;
        };
        if total
            .checked_add(area)
            .is_none_or(|n| n > image_core::MAX_ANIMATION_PIXELS)
        {
            d.diagnostics.push(Diagnostic::new(
                "page-limit",
                None,
                "BAM v2 pages exceed the animation limit",
            ));
            continue;
        }
        total += area;
        pages.insert(
            page,
            Texture {
                width,
                height,
                format: Format::Bc3,
                rgba: bytes[8..].to_vec(),
            },
        );
    }
    let mut decoded = Vec::new();
    for &i in indices {
        match d.decode(i, &pages) {
            Ok(f) => decoded.push(Some(f)),
            Err(e) => {
                d.diagnostics
                    .push(Diagnostic::new("frame-data", Some(i), e.to_string()));
                decoded.push(None);
            }
        }
    }
    let records = decoded
        .iter()
        .zip(indices)
        .map(|(f, &i)| {
            let entry = d.frames.get(i);
            let (width, height, x, y) = entry.map_or((0, 0, 0, 0), |f| {
                (
                    u32::from(f.width),
                    u32::from(f.height),
                    i32::from(f.center_x),
                    i32::from(f.center_y),
                )
            });
            Ok(PacketFrame {
                index: u32::try_from(i).map_err(|_| failure(Error::TooLarge))?,
                width,
                height,
                offset_x: x,
                offset_y: y,
                pixels: f.as_ref().map_or(&[][..], |f| f.pixels.as_slice()),
                model: ColourModel::Rgba,
                anchor_x2: x * 2,
                anchor_y: y,
                readable: f.is_some(),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let mut output = BTreeMap::new();
    output.insert(
        "frames.img".into(),
        packet::pack(&records, None, 0, 0).map_err(failure)?,
    );
    output.insert("diagnostics.json".into(), json_bytes(&d.diagnostics)?);
    interchange::pack_files(&output).map_err(failure)
}
fn write_bam(bytes: &[u8], extra: &mut Encode) -> Result<Vec<u8>, Failure> {
    let a = model(bytes, extra)?;
    let output = bam_v2::encode(
        &a,
        bam_v2::WriteOptions {
            base_page: extra.base_page,
            source_blocks: extra.source_blocks.take(),
            retained_frames: extra.retained_frames.take(),
        },
    )
    .map_err(failure)?;
    let mut files = BTreeMap::new();
    files.insert("image.bam".into(), output.bam);
    for (page, bytes) in output.pages {
        files.insert(format!("MOS{page:04}.PVRZ"), bytes);
    }
    interchange::pack_files(&files).map_err(failure)
}
