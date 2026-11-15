use image_core::{ColourModel, Error};
use image_ie::{bam::Bam, bmp::Bmp, colours};

fn hex(s: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    s.split_whitespace()
        .flat_map(|part| part.as_bytes().as_chunks::<2>().0)
        .map(|p| Ok(u8::from_str_radix(std::str::from_utf8(p)?, 16)?))
        .collect()
}
fn bam_bytes() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    hex(include_str!("fixtures/raw-rle.bam.hex"))
}
#[test]
fn independent_bam_tables_pixels_alpha_and_verbatim() {
    let source = bam_bytes().unwrap();
    let d = Bam::open(source.clone()).unwrap();
    assert_eq!(d.frames.len(), 2);
    assert_eq!(d.sequences, vec![vec![0, 1]]);
    assert_eq!(d.palette[0], [1, 2, 3, 255]);
    assert_eq!(d.palette[1], [4, 5, 6, 128]);
    assert_eq!(d.palette[2], [0, 0, 0, 255]);
    let raw = d.decode(0).unwrap();
    assert_eq!((raw.width, raw.height, raw.offset_x, raw.offset_y), (3, 1, -2, 4));
    assert_eq!(raw.pixels, [1, 7, 1]);
    assert_eq!(d.decode(1).unwrap().pixels, [7, 7, 1, 7]);
    assert_eq!(d.unchanged_bytes(), source);
    assert!(d.diagnostics.is_empty());
}
#[test]
fn selected_decode_writes_only_the_supplied_frame_span() {
    let d = Bam::open(bam_bytes().unwrap()).unwrap();
    let mut packet = [99; 9];
    d.decode_into(0, &mut packet[1..4]).unwrap();
    d.decode_into(1, &mut packet[4..8]).unwrap();
    assert_eq!(packet, [99, 1, 7, 1, 7, 7, 1, 7, 99]);
    assert_eq!(
        d.decode_into(1, &mut packet[..3]).unwrap_err(),
        Error::Invalid("BAM output span has the wrong length".into())
    );
}
#[test]
fn host_inflated_documents_keep_wrapper_validation_and_bytes() {
    let inner = bam_bytes().unwrap();
    let wrapper = image_ie::bamc::encode(&inner).unwrap();
    let native = Bam::open(wrapper.clone()).unwrap();
    assert_eq!(Bam::open_inflated(wrapper.clone(), inner.clone()).unwrap(), native);
    let mut mismatch = wrapper;
    mismatch[8..12].copy_from_slice(&1_u32.to_le_bytes());
    let d = Bam::open_inflated(mismatch.clone(), inner).unwrap();
    assert_eq!(d.diagnostics[0].code, "wrapper-size");
    assert_eq!(d.unchanged_bytes(), mismatch);
    assert_eq!(
        Bam::open_inflated(b"BAM V1  ".to_vec(), Vec::new()).unwrap_err(),
        Error::NotFormat
    );
}
#[test]
fn edited_bam_retains_encoding_and_reopens() {
    let d = Bam::open(bam_bytes().unwrap()).unwrap();
    let mut model = d.animation().unwrap();
    model.frames[0].pixels[0] = 8;
    model.frames[1].offset_x = -12;
    let bytes = d.write(&model).unwrap();
    let reopened = Bam::open(bytes).unwrap();
    assert_eq!(reopened.animation().unwrap(), model);
    assert!(!reopened.frames[0].rle);
    assert!(reopened.frames[1].rle);
    model.frames[0].width = 65536;
    assert!(d.write(&model).is_err());
}
#[test]
fn recognizable_damage_opens_and_wrong_identity_refuses() {
    assert_eq!(Bam::open(b"not a bam".to_vec()).unwrap_err(), Error::NotFormat);
    let d = Bam::open(b"BAM V1  ".to_vec()).unwrap();
    assert_eq!(d.diagnostics[0].code, "truncated-header");
    assert_eq!(d.unchanged_bytes(), b"BAM V1  ");
    let wrapper = Bam::open(b"BAMCV1  ".to_vec()).unwrap();
    assert_eq!(wrapper.diagnostics[0].code, "truncated-wrapper");
    let bmp = Bmp::open(b"BM".to_vec()).unwrap();
    assert_eq!(bmp.diagnostics[0].code, "truncated-header");
    assert!(bmp.decode().is_err());
}
#[test]
fn bamc_one_owned_inner_and_exact_wrapper_preservation() {
    let source = bam_bytes().unwrap();
    let wrapped = image_ie::bamc::encode(&source).unwrap();
    let d = Bam::open(wrapped.clone()).unwrap();
    assert!(d.compressed());
    assert_eq!(d.unchanged_bytes(), wrapped);
    assert_eq!(d.decode(1).unwrap().pixels, [7, 7, 1, 7]);
    assert_eq!(d.decode(0).unwrap().pixels, [1, 7, 1]);
    let model = d.animation().unwrap();
    assert_eq!(Bam::open(d.write(&model).unwrap()).unwrap().animation().unwrap(), model);
}
#[test]
fn independent_bmp_pixels_and_edited_bitfield_alpha() {
    let source = hex(include_str!("fixtures/rgb24.bmp.hex")).unwrap();
    let d = Bmp::open(source.clone()).unwrap();
    let frame = d.decode().unwrap();
    assert_eq!((frame.width, frame.height), (2, 1));
    assert_eq!(frame.pixels, [1, 2, 3, 255, 4, 5, 6, 255]);
    assert_eq!(d.unchanged_bytes(), source);
    assert_eq!(frame.validate(ColourModel::Rgba).unwrap(), 2);
    let mut edited = frame;
    edited.pixels[3] = 128;
    assert_eq!(
        Bmp::open(image_ie::bmp::encode(&edited).unwrap())
            .unwrap()
            .decode()
            .unwrap(),
        edited
    );
}
#[test]
fn colours_fallback_mirrors_gap_and_shadow() {
    let palette = [[90, 80, 70, 60]; 256];
    let gradients = vec![std::array::from_fn(|i| [u8::try_from(i).unwrap(), 2, 3, 255])];
    let out = colours::apply(&palette, &gradients, &[255; 7]);
    assert_eq!(out[1], [0, 0, 0, 255]);
    assert_eq!(out[4], [0, 2, 3, 255]);
    assert_eq!(out[0x58], [1, 2, 3, 255]);
    assert_eq!(out[0xa8], palette[0xa8]);
    assert_eq!(out[255], [8, 2, 3, 255]);
}

#[test]
fn model_noop_write_retains_layout_short_palette_and_tail() {
    let source = bam_bytes().unwrap();
    let d = Bam::open(source.clone()).unwrap();
    assert_eq!(d.write(&d.animation().unwrap()).unwrap(), source);
}
#[test]
fn strict_bam_write_refuses_unrepresentable_alpha() {
    let d = Bam::open(bam_bytes().unwrap()).unwrap();
    let mut model = d.animation().unwrap();
    model.palette.as_mut().unwrap()[0][3] = 0;
    assert!(d.write(&model).is_err());
}
#[test]
fn pair_split_compacts_and_combine_rebases_valid_east_references() {
    use image_ie::pair::{self, Blocks};
    let d = Bam::open(bam_bytes().unwrap()).unwrap();
    let mut base = d.animation().unwrap();
    base.sequences = vec![vec![0], vec![1], vec![0], vec![1], vec![0], vec![], vec![], vec![]];
    let mut east = base.clone();
    east.sequences = vec![vec![], vec![], vec![], vec![], vec![], vec![1, 65535], vec![0], vec![1]];
    let combined = pair::combine(&base, &east, 7, 7).unwrap();
    assert_eq!(combined.sequences[5], [3]);
    let (west, east) = pair::split(&combined, Blocks::default()).unwrap();
    assert_eq!(west.frames.len(), 2);
    assert_eq!(east.frames.len(), 2);
    assert_eq!(west.sequences[5], Vec::<usize>::new());
    assert_eq!(east.frames[0], combined.frames[3]);
    assert_eq!(east.sequences[5], [0]);
    assert!(
        pair::split(
            &combined,
            Blocks {
                stride: 0,
                base_slots: 5
            }
        )
        .is_err()
    );
    assert!(pair::combine(&base, &east, 7, 8).is_err());
}
#[test]
fn every_prefix_after_identity_opens_without_panicking() {
    let source = bam_bytes().unwrap();
    for end in 8..=source.len() {
        assert!(Bam::open(source[..end].to_vec()).is_ok());
    }
    let source = hex(include_str!("fixtures/rgb24.bmp.hex")).unwrap();
    for end in 2..=source.len() {
        assert!(Bmp::open(source[..end].to_vec()).is_ok());
    }
}
#[test]
fn empty_cycle_sentinel_and_invalid_frame_reference_are_distinct() {
    let mut source = bam_bytes().unwrap();
    source[48..52].copy_from_slice(&[0, 0, 255, 255]);
    let empty = Bam::open(source.clone()).unwrap();
    assert_eq!(empty.sequences, [Vec::<usize>::new()]);
    assert_eq!(empty.diagnostics, []);
    source[48..52].copy_from_slice(&[1, 0, 0, 0]);
    source[60..62].copy_from_slice(&[255, 255]);
    let invalid = Bam::open(source).unwrap();
    assert_eq!(invalid.sequences, [vec![65535]]);
    assert_eq!(invalid.diagnostics[0].code, "frame-reference");
    let mut changed = invalid.animation().unwrap();
    changed.frames[0].offset_x += 1;
    let encoded = Bam::open(invalid.write(&changed).unwrap()).unwrap();
    assert_eq!(encoded.sequences, [vec![65535]]);
    assert_eq!(encoded.animation().unwrap().frames, changed.frames);
}

#[test]
fn selected_rle_damage_adds_one_diagnostic_and_keeps_other_frames() {
    let mut source = bam_bytes().unwrap();
    source.truncate(70);
    let mut d = Bam::open(source).unwrap();
    assert_eq!(d.diagnostics, []);
    assert!(d.decode_diagnosed(1).is_err());
    assert_eq!(d.diagnostics[0].code, "frame-decode");
    assert_eq!(d.diagnostics[0].frame, Some(1));
    assert!(d.decode_diagnosed(1).is_err());
    assert_eq!(d.diagnostics.len(), 1);
    assert_eq!(d.decode(0).unwrap().pixels, [1, 7, 1]);
}

#[test]
fn independent_indexed_bmp_top_down_nibbles_padding_and_missing_colours() {
    let bytes = hex(include_str!("fixtures/indexed4.bmp.hex")).unwrap();
    let d = Bmp::open(bytes).unwrap();
    assert_eq!(d.palette_len, 16);
    assert_eq!(d.palette.unwrap()[1], [4, 5, 6, 255]);
    assert_eq!(
        d.decode().unwrap().pixels,
        [
            4, 5, 6, 255, 1, 2, 3, 255, 0, 0, 0, 0, 1, 2, 3, 255, 4, 5, 6, 255, 4, 5, 6, 255
        ]
    );
}
#[test]
fn declared_bam_pixel_limit_keeps_geometry_but_blocks_allocation() {
    let mut source = bam_bytes().unwrap();
    source[24..28].copy_from_slice(&[255; 4]);
    let d = Bam::open(source).unwrap();
    assert_eq!((d.frames[0].width, d.frames[0].height), (65535, 65535));
    assert!(!d.frames[0].readable);
    assert_eq!(d.diagnostics[0].code, "frame-data");
    assert!(d.decode(0).is_err());
}

#[test]
fn independent_stored_bamc_and_bitfields_alpha() {
    let bytes = hex(include_str!("fixtures/stored.bamc.hex")).unwrap();
    let d = Bam::open(bytes.clone()).unwrap();
    assert_eq!(d.bytes(), bam_bytes().unwrap());
    assert_eq!(d.unchanged_bytes(), bytes);
    assert_eq!(d.decode(1).unwrap().pixels, [7, 7, 1, 7]);
    let bmp = Bmp::open(hex(include_str!("fixtures/bitfields32.bmp.hex")).unwrap()).unwrap();
    assert_eq!(bmp.decode().unwrap().pixels, [1, 2, 3, 128]);
}

#[test]
fn repeated_bamc_anchor_edits_reuse_owned_payload_and_preserve_encodings() {
    let bytes = hex(include_str!("fixtures/stored.bamc.hex")).unwrap();
    let mut d = Bam::open(bytes).unwrap();
    let raw = d.raw_encoding(1).unwrap().to_vec();
    d.set_offset(1, -12, 17).unwrap();
    d.set_offset(0, 9, -8).unwrap();
    assert_eq!(d.raw_encoding(1).unwrap(), raw);
    assert_eq!(
        (d.decode(1).unwrap().offset_x, d.decode(1).unwrap().offset_y),
        (-12, 17)
    );
    let reopened = Bam::open(d.unchanged_bytes().to_vec()).unwrap();
    assert_eq!(
        (
            reopened.decode(0).unwrap().offset_x,
            reopened.decode(0).unwrap().offset_y
        ),
        (9, -8)
    );
    assert_eq!(reopened.raw_encoding(1).unwrap(), raw);
    let before = d.unchanged_bytes().to_vec();
    assert!(d.set_offset(0, 32768, 0).is_err());
    assert_eq!(d.unchanged_bytes(), before);
}

#[test]
fn unchanged_invalid_references_and_playback_only_edits_preserve_source() {
    let mut source = bam_bytes().unwrap();
    source[60..62].copy_from_slice(&65535_u16.to_le_bytes());
    let d = Bam::open(source.clone()).unwrap();
    let mut a = d.animation().unwrap();
    a.fps = 43;
    assert_eq!(d.write(&a).unwrap(), source);
    a.frames[0].offset_x += 1;
    let edited = Bam::open(d.write(&a).unwrap()).unwrap().animation().unwrap();
    assert_eq!(edited.sequences, a.sequences);
    assert_eq!(edited.frames, a.frames);
}

#[test]
fn bmp_palette_survives_unsupported_pixels_and_invalid_dimensions() {
    let mut bytes = hex(include_str!("fixtures/indexed4.bmp.hex")).unwrap();
    bytes[30..34].copy_from_slice(&1_u32.to_le_bytes());
    let d = Bmp::open(bytes.clone()).unwrap();
    assert_eq!(d.palette.unwrap()[1], [4, 5, 6, 255]);
    assert!(!d.readable());
    bytes[18..22].copy_from_slice(&0_i32.to_le_bytes());
    let d = Bmp::open(bytes).unwrap();
    assert_eq!(d.palette.unwrap()[1], [4, 5, 6, 255]);
    assert!(!d.readable());
}
#[test]
fn zero_area_rle_does_not_dereference_its_unused_data_offset() {
    let mut bytes = bam_bytes().unwrap();
    bytes[36..40].fill(0);
    bytes[44..48].copy_from_slice(&0x7fff_ffff_u32.to_le_bytes());
    let d = Bam::open(bytes).unwrap();
    assert_eq!(d.decode(1).unwrap().pixels, Vec::<u8>::new());
    assert_eq!(d.raw_encoding(1).unwrap(), &[] as &[u8]);
}

#[test]
fn bamc_write_refuses_non_bam_and_damaged_inner_documents() {
    assert!(matches!(image_ie::bamc::encode(b"not a BAM"), Err(Error::Invalid(_))));
    assert!(matches!(image_ie::bamc::encode(b"BAM V1  "), Err(Error::Invalid(_))));
    let mut damaged = bam_bytes().unwrap();
    damaged.truncate(70);
    assert!(image_ie::bamc::encode(&damaged).is_err());
}
