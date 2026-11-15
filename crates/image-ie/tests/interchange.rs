//! BAM directory fidelity across source containers, PNGs and rebuilt containers.
use image_core::{
    Animation, Frame,
    interchange::{self, Manifest, Meta},
};
use image_ie::{
    animation_document::MemberDocument,
    bam::{self, Bam},
    bam_v2,
};
use std::collections::BTreeMap;

fn indexed() -> Animation {
    Animation {
        frames: vec![Frame {
            width: 2,
            height: 1,
            offset_x: -3,
            offset_y: 5,
            pixels: vec![0, 1],
        }],
        sequences: vec![vec![0]],
        fps: 15,
        ..Animation::default()
    }
}
fn directory(source: &Bam) -> Result<BTreeMap<String, Vec<u8>>, image_core::Error> {
    interchange::export_directory(
        &source.animation()?,
        &Meta {
            source_format: "bam".into(),
            fps: Some(15),
            transparent_index: Some(source.transparent),
            ..Meta::default()
        },
        &vec!["none".into(); source.sequences.len()],
    )
}
fn rebuilt(source: &Bam) -> Result<Animation, image_core::Error> {
    let (animation, _) = interchange::import_directory(&directory(source)?)?;
    Bam::open(bam::encode(&animation, source.transparent, &[])?)?.animation()
}
#[test]
fn interchange_keeps_a_frame_shared_within_a_cycle() {
    let mut animation = indexed();
    animation.sequences = vec![vec![0, 0]];
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
}

#[test]
fn interchange_keeps_a_frame_shared_across_cycles() {
    let mut animation = indexed();
    animation.sequences = vec![vec![0], vec![0]];
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
}

#[test]
fn interchange_keeps_frames_used_once_in_a_reordered_lookup() {
    let mut animation = indexed();
    animation.frames.push(Frame {
        width: 1,
        height: 2,
        offset_x: 7,
        offset_y: -9,
        pixels: vec![2, 3],
    });
    animation.sequences = vec![vec![1, 0]];
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
}

#[test]
fn interchange_keeps_unused_frames_in_table_order() {
    let mut animation = indexed();
    animation.frames.push(Frame {
        width: 1,
        height: 2,
        offset_x: 7,
        offset_y: -9,
        pixels: vec![2, 3],
    });
    animation.sequences = vec![vec![1]];
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
    assert!(directory(&source).unwrap().contains_key("frames/000.png"));
}

#[test]
fn interchange_keeps_missing_cycle_entries_at_their_original_positions() {
    let mut animation = indexed();
    animation.sequences = vec![vec![0, 0, 0]];
    let mut bytes = bam::encode(&animation, 0, &[]).unwrap();
    // One valid table frame; the lookup refers beyond it.
    let lut = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    bytes[lut + 2..lut + 4].copy_from_slice(&19_u16.to_le_bytes());
    let source = Bam::open(bytes).unwrap();
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
}

#[test]
fn interchange_wraps_preserved_missing_cycle_entries_in_bamc() {
    let mut animation = indexed();
    animation.sequences[0] = vec![0, 65535, 0];
    let inner = bam::encode(&animation, 0, &[]).unwrap();
    let wrapper = image_ie::bamc::encode(&inner).unwrap();
    let source = Bam::open(wrapper).unwrap();
    let (restored, _) = interchange::import_directory(&directory(&source).unwrap()).unwrap();
    let bytes = image_ie::bamc::encode(&bam::encode(&restored, 0, &[]).unwrap()).unwrap();
    assert_eq!(Bam::open(bytes).unwrap().animation().unwrap(), animation);
}
#[test]
fn interchange_keeps_zero_size_geometry_without_a_png() {
    let mut animation = indexed();
    animation.frames[0].width = 0;
    animation.frames[0].height = 7;
    animation.frames[0].pixels.clear();
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    let files = directory(&source).unwrap();
    assert!(files.keys().all(|name| !name.ends_with(".png")));
    assert_eq!(rebuilt(&source).unwrap(), source.animation().unwrap());
}
#[test]
fn interchange_keeps_palette_alpha_including_the_transparent_slot() {
    let mut animation = indexed();
    let palette = animation.palette.as_mut().unwrap();
    for (entry, alpha) in palette.iter_mut().zip(1_u8..=255) {
        entry[3] = alpha;
    }
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    let files = directory(&source).unwrap();
    let png = image_core::png::Png::open(files["00/000.png"].clone())
        .unwrap()
        .decode()
        .unwrap();
    assert_eq!(png.palette.unwrap()[0][3], 0);
    assert_eq!(png.palette.unwrap()[1][3], 2);
    assert_eq!(rebuilt(&source).unwrap().palette, source.animation().unwrap().palette);
}

#[test]
fn interchange_maps_stored_bam_zero_alpha_to_opaque_png_entries() {
    let source = Bam::open(bam::encode(&indexed(), 0, &[]).unwrap()).unwrap();
    let files = directory(&source).unwrap();
    let png = image_core::png::Png::open(files["00/000.png"].clone())
        .unwrap()
        .decode()
        .unwrap();
    let palette = png.palette.unwrap();
    assert_eq!(palette[0][3], 0);
    assert_eq!(palette[1][3], 255);
    assert_eq!(rebuilt(&source).unwrap().palette.unwrap()[0][3], 255);
    let manifest: Manifest = serde_json::from_slice(&files["manifest.json"]).unwrap();
    assert_eq!(manifest.manifest_version, 1);
}

#[test]
fn interchange_v2_retains_bc1_page_bytes_and_layout_after_a_pixel_edit() {
    use image_ie::bam_v2::Block;
    let frame = Frame {
        width: 4,
        height: 4,
        offset_x: 0,
        offset_y: 0,
        pixels: vec![0; 64],
    };
    let animation = Animation {
        model: image_core::ColourModel::Rgba,
        palette: None,
        frames: vec![frame.clone(), frame],
        sequences: vec![vec![0, 1]],
        ..Animation::default()
    };
    let output = bam_v2::encode(
        &animation,
        bam_v2::WriteOptions {
            source_blocks: Some(vec![
                vec![Block {
                    page: 7,
                    source_x: 0,
                    source_y: 0,
                    width: 4,
                    height: 4,
                    target_x: 0,
                    target_y: 0,
                }],
                vec![Block {
                    page: 7,
                    source_x: 4,
                    source_y: 0,
                    width: 4,
                    height: 4,
                    target_x: 0,
                    target_y: 0,
                }],
            ]),
            ..Default::default()
        },
    )
    .unwrap();
    let mut payload = vec![0; 52];
    payload[..4].copy_from_slice(b"PVR\x03");
    for (at, value) in [(8, 7_u32), (24, 4), (28, 8), (32, 1), (36, 1), (40, 1), (44, 1)] {
        payload[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    payload.extend([0x00, 0xf8, 0x1f, 0x00, 0xe4, 0xe4, 0xe4, 0xe4].repeat(2));
    let mut page = u32::try_from(payload.len()).unwrap().to_le_bytes().to_vec();
    page.extend(miniz_oxide::deflate::compress_to_vec_zlib(&payload, 6));
    let document = MemberDocument::open(output.bam, &BTreeMap::from([("MOS0007.PVRZ".into(), page.clone())])).unwrap();
    let mut edited = document.animation().unwrap();
    edited.frames[1].pixels.fill(255);
    let output = document
        .write(
            Some(&edited),
            Some(&bam_v2::WriteOptions {
                base_page: Some(8),
                ..Default::default()
            }),
        )
        .unwrap();
    assert_eq!(output.pages[&7], page);
    assert_eq!(
        image_ie::pvrz::Pvrz::open(output.pages[&7].clone()).unwrap().format,
        Some(image_ie::bc::Format::Bc1)
    );
    assert_eq!(
        image_ie::pvrz::Pvrz::open(output.pages[&8].clone()).unwrap().format,
        Some(image_ie::bc::Format::Bc3)
    );
    let original = document.source_blocks().unwrap();
    let encoded = bam_v2::BamV2::open(output.bam).unwrap();
    assert_eq!(encoded.frame_blocks(&encoded.frames[0]), original[0]);
}
#[test]
fn interchange_keeps_the_palette_when_no_frame_png_exists() {
    let mut animation = indexed();
    animation.frames.clear();
    animation.sequences = vec![vec![]];
    animation.palette.as_mut().unwrap()[137] = [2, 7, 99, 77];
    let source = Bam::open(bam::encode(&animation, 0, &[]).unwrap()).unwrap();
    assert_eq!(rebuilt(&source).unwrap().palette, source.animation().unwrap().palette);
}
#[test]
fn interchange_accepts_both_manifest_versions_and_rejects_unknown_fields() {
    let files = directory(&Bam::open(bam::encode(&indexed(), 0, &[]).unwrap()).unwrap()).unwrap();
    let mut manifest: Manifest = serde_json::from_slice(&files["manifest.json"]).unwrap();
    manifest.manifest_version = 2;
    assert!(manifest.validate().is_ok());
    let mut value = serde_json::to_value(manifest).unwrap();
    value["unknown"] = 1.into();
    assert!(serde_json::from_value::<Manifest>(value).is_err());
}
#[test]
fn interchange_v2_keeps_unchanged_frame_blocks_when_another_frame_changes() {
    let frame = Frame {
        width: 4,
        height: 4,
        offset_x: 0,
        offset_y: 0,
        pixels: vec![75; 64],
    };
    let animation = Animation {
        model: image_core::ColourModel::Rgba,
        palette: None,
        frames: vec![frame.clone(), frame],
        sequences: vec![vec![0, 1]],
        ..Animation::default()
    };
    let output = bam_v2::encode(
        &animation,
        bam_v2::WriteOptions {
            base_page: Some(7),
            ..Default::default()
        },
    )
    .unwrap();
    let resources = output
        .pages
        .iter()
        .map(|(page, bytes)| (format!("MOS{page:04}.PVRZ"), bytes.clone()))
        .collect();
    let document = MemberDocument::open(output.bam, &resources).unwrap();
    let original = document.source_blocks().unwrap();
    let mut edited = document.animation().unwrap();
    edited.frames[1].pixels.fill(255);
    let output = document
        .write(
            Some(&edited),
            Some(&bam_v2::WriteOptions {
                base_page: Some(8),
                ..Default::default()
            }),
        )
        .unwrap();
    let encoded = bam_v2::BamV2::open(output.bam).unwrap();
    assert_eq!(encoded.frame_blocks(&encoded.frames[0]), original[0]);
    assert_eq!(output.pages[&7], resources["MOS0007.PVRZ"]);
    assert!(output.pages.contains_key(&8));
}

#[test]
fn interchange_v2_uses_original_cycle_positions_for_equal_pixel_frames() {
    let frame = Frame {
        width: 4,
        height: 4,
        offset_x: 0,
        offset_y: 0,
        pixels: vec![75; 64],
    };
    let animation = Animation {
        model: image_core::ColourModel::Rgba,
        palette: None,
        frames: vec![frame.clone(), frame],
        sequences: vec![vec![1], vec![0]],
        ..Animation::default()
    };
    let output = bam_v2::encode(
        &animation,
        bam_v2::WriteOptions {
            base_page: Some(7),
            ..Default::default()
        },
    )
    .unwrap();
    let resources = output
        .pages
        .iter()
        .map(|(page, bytes)| (format!("MOS{page:04}.PVRZ"), bytes.clone()))
        .collect();
    let source = MemberDocument::open(output.bam, &resources).unwrap();
    let original = source.animation().unwrap();
    let files = interchange::export_directory(
        &original,
        &Meta {
            source_format: "bamv2".into(),
            ..Meta::default()
        },
        &["none".into(), "none".into()],
    )
    .unwrap();
    let blocks = source.source_blocks().unwrap();
    // The reordered lookup exports a frame table, so every frame keeps its own blocks.
    let (imported, _) = interchange::import_directory(&files).unwrap();
    let encoded = bam_v2::BamV2::open(source.write(Some(&imported), None).unwrap().bam).unwrap();
    assert_eq!(encoded.frame_blocks(&encoded.frames[0]), blocks[0]);
    assert_eq!(encoded.frame_blocks(&encoded.frames[1]), blocks[1]);
    // A v1 directory, as older exports wrote it, holds one frame per cycle position in traversal
    // order; the original cycle positions still select each frame's blocks.
    let legacy = Animation {
        frames: vec![original.frames[1].clone(), original.frames[0].clone()],
        sequences: vec![vec![0], vec![1]],
        ..original.clone()
    };
    let files = interchange::export_directory(
        &legacy,
        &Meta {
            source_format: "bamv2".into(),
            ..Meta::default()
        },
        &["none".into(), "none".into()],
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&files["manifest.json"]).contains("\"manifestVersion\": 1"));
    let (imported, _) = interchange::import_directory(&files).unwrap();
    let encoded = bam_v2::BamV2::open(source.write(Some(&imported), None).unwrap().bam).unwrap();
    assert_eq!(encoded.frame_blocks(&encoded.frames[0]), blocks[1]);
    assert_eq!(encoded.frame_blocks(&encoded.frames[1]), blocks[0]);
}
