//! Independent block vectors and explicit table fixtures.
use image_core::{Animation, ColourModel, Frame};
use image_ie::{
    bam_v2::{self, BamV2, WriteOptions},
    bc::{self, Format},
    pvrz::Pvrz,
};
use std::collections::BTreeMap;

fn fixture() -> Vec<u8> {
    let mut b = vec![0; 32 + 24 + 4 + 56];
    b[..8].copy_from_slice(b"BAM V2  ");
    for (at, n) in [(8, 2_u32), (12, 1), (16, 2), (20, 32), (24, 56), (28, 60)] {
        b[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    for (at, n) in [
        (32, 4_u16),
        (34, 4),
        (36, 65534),
        (38, 3),
        (42, 1),
        (44, 4),
        (46, 4),
        (52, 1),
        (54, 1),
        (56, 2),
    ] {
        b[at..at + 2].copy_from_slice(&n.to_le_bytes());
    }
    for (at, n) in [(60, 7_u32), (72, 4), (76, 4), (88, 9), (100, 4), (104, 4)] {
        b[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    b
}
#[test]
fn independent_bc1_modes_and_rounding() -> Result<(), Box<dyn std::error::Error>> {
    let four = bc::decode_block(&[0x00, 0xf8, 0x1f, 0x00, 0xe4, 0xe4, 0xe4, 0xe4], Format::Bc1)?;
    assert_eq!(
        &four[..4],
        &[[255, 0, 0, 255], [0, 0, 255, 255], [170, 0, 85, 255], [85, 0, 170, 255]]
    );
    let three = bc::decode_block(&[0x00, 0x00, 0xff, 0xff, 0xe4, 0xe4, 0xe4, 0xe4], Format::Bc1)?;
    assert_eq!(
        &three[..4],
        &[[0, 0, 0, 255], [255, 255, 255, 255], [128, 128, 128, 255], [0, 0, 0, 0]]
    );
    assert_eq!(
        bc::decode(&[0, 0, 255, 255, 0xe4, 0xe4, 0xe4, 0xe4], 3, 1, Format::Bc1)?,
        vec![0, 0, 0, 255, 255, 255, 255, 255, 128, 128, 128, 255]
    );
    Ok(())
}
#[test]
fn independent_bc3_alpha_ramps_and_split_index() -> Result<(), Box<dyn std::error::Error>> {
    let mut block = [0_u8; 16];
    block[0] = 255;
    let indices = (0..16).fold(0_u64, |v, i| v | ((i % 8) as u64) << (i * 3));
    block[2..8].copy_from_slice(&indices.to_le_bytes()[..6]);
    block[10..12].copy_from_slice(&65535_u16.to_le_bytes());
    block[12..16].fill(0xff);
    let decoded = bc::decode_block(&block, Format::Bc3)?;
    assert_eq!(
        decoded.map(|p| p[3]),
        [255, 0, 219, 182, 146, 109, 73, 36, 255, 0, 219, 182, 146, 109, 73, 36]
    );
    assert!(decoded.iter().all(|p| p[..3] == [170, 170, 170]));
    block[0] = 0;
    block[1] = 255;
    assert_eq!(
        bc::decode_block(&block, Format::Bc3)?.map(|p| p[3]),
        [0, 255, 51, 102, 153, 204, 0, 255, 0, 255, 51, 102, 153, 204, 0, 255]
    );
    Ok(())
}
#[test]
fn encoder_matches_uniform_block_vector() -> Result<(), Box<dyn std::error::Error>> {
    let out = bc::encode_bc3(&[255, 0, 0, 127], 1, 1)?;
    assert_eq!(out, [127, 127, 0, 0, 0, 0, 0, 0, 0, 248, 0, 248, 0, 0, 0, 0]);
    Ok(())
}
#[test]
fn discovers_selected_pages_and_composes_only_selected_frame() -> Result<(), Box<dyn std::error::Error>> {
    let mut d = BamV2::open(fixture())?;
    assert_eq!(d.required_pages(None), [7, 9]);
    assert_eq!(d.required_pages(Some(&[0])), [7]);
    assert!(d.diagnostics.is_empty());
    let pages = BTreeMap::from([(
        7,
        image_ie::pvrz::Texture {
            width: 4,
            height: 4,
            format: Format::Bc1,
            rgba: [255, 0, 0, 255].repeat(16),
        },
    )]);
    let f = d.decode(0, &pages)?;
    assert_eq!((f.offset_x, f.offset_y), (-2, 3));
    assert_eq!(f.pixels, [255, 0, 0, 255].repeat(16));
    assert!(d.diagnostics.is_empty());
    assert_eq!(d.decode(1, &pages)?.pixels, vec![0; 64]);
    assert!(d.diagnostics.iter().any(|d| d.code == "missing-page"));
    Ok(())
}
#[test]
fn recognizable_faults_remain_documents() -> Result<(), Box<dyn std::error::Error>> {
    let source = b"BAM V2  ".to_vec();
    let d = BamV2::open(source.clone())?;
    assert_eq!(d.bytes(), source);
    assert_eq!(d.diagnostics[0].code, "truncated-header");
    let p = Pvrz::open(vec![0, 0, 0, 0])?;
    assert_eq!(p.bytes(), [0, 0, 0, 0]);
    assert!(!p.diagnostics.is_empty());
    assert!(p.decode().is_err());
    assert!(BamV2::open(b"BAM V1  ".to_vec()).is_err());
    Ok(())
}
#[test]
fn strict_write_allocates_pages_and_reopens() -> Result<(), Box<dyn std::error::Error>> {
    let a = Animation {
        model: ColourModel::Rgba,
        palette: None,
        frames: vec![Frame {
            width: 1,
            height: 1,
            offset_x: -3,
            offset_y: 2,
            pixels: vec![255, 0, 0, 127],
        }],
        sequences: vec![vec![0]],
        ..Animation::default()
    };
    assert!(bam_v2::encode(&a, WriteOptions::default()).is_err());
    let out = bam_v2::encode(
        &a,
        WriteOptions {
            base_page: Some(420),
            ..WriteOptions::default()
        },
    )?;
    let page = Pvrz::open(out.pages[&420].clone())?.decode()?;
    let mut d = BamV2::open(out.bam)?;
    assert_eq!(d.required_pages(None), [420]);
    let f = d.decode(0, &BTreeMap::from([(420, page)]))?;
    assert_eq!(f, a.frames[0]);
    let retained = bam_v2::encode(
        &a,
        WriteOptions {
            source_blocks: Some(vec![d.blocks]),
            ..WriteOptions::default()
        },
    )?;
    assert!(retained.pages.is_empty());
    let mut invalid = a;
    invalid.frames[0].offset_x = 32768;
    assert!(
        bam_v2::encode(
            &invalid,
            WriteOptions {
                base_page: Some(420),
                ..WriteOptions::default()
            }
        )
        .is_err()
    );
    Ok(())
}
