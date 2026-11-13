use image_fallout::{frm::Frm, pal::Pal};

// Independent wire vector: one 2x1 frame, all six rotations alias it, opaque tail.
fn frm() -> Vec<u8> {
    let mut b = vec![0; 76];
    b[3] = 4;
    b[5] = 10;
    b[9] = 1;
    b[11] = 3;
    b[23] = 2;
    b[61] = 14;
    b[63] = 2;
    b[65] = 1;
    b[69] = 2;
    b[70..72].copy_from_slice(&(-2_i16).to_be_bytes());
    b[74..76].copy_from_slice(&[7, 9]);
    b.extend([99, 0]);
    b
}

#[test]
fn pal_preserves_tail_and_sentinel() {
    let mut raw = vec![0; 33536];
    raw[..3].fill(255);
    raw[3..6].copy_from_slice(&[63, 16, 1]);
    raw[800] = 91;
    let mut p = Pal::open(raw.clone(), true).unwrap();
    assert_eq!(p.palette().unwrap()[0], [255, 255, 255, 255]);
    assert_eq!(p.palette().unwrap()[1], [255, 65, 4, 255]);
    assert_eq!(p.encode().unwrap(), raw);
    let mut colours = *p.palette().unwrap();
    colours[1] = [4, 8, 12, 255];
    p.replace(colours);
    let out = p.encode().unwrap();
    assert_eq!(&out[3..6], &[1, 2, 3]);
    assert_eq!(&out[768..], &raw[768..]);
    assert_eq!(Pal::open(out, true).unwrap().palette().unwrap()[1], colours[1]);
}

#[test]
fn frm_tables_alias_and_decode_selectively() {
    let raw = frm();
    let doc = Frm::open(raw.clone()).unwrap();
    assert_eq!(doc.frames.len(), 1);
    assert!(doc.sequences.iter().all(|s| s == &[0]));
    assert_eq!(doc.pixels(0).unwrap(), &[7, 9]);
    assert_eq!(doc.anchor(0, 0).unwrap(), (-4, -2));
    assert_eq!(doc.original(), raw);
    assert!(doc.diagnostics.iter().any(|d| d.code == "trailing-bytes"));
    let mut a = doc.animation().unwrap();
    a.frames[0].offset_x = 12;
    let out = image_fallout::frm::encode(&a).unwrap();
    let edited = Frm::open(out).unwrap();
    assert_eq!(edited.frames[0].offset_x, 12);
    assert_eq!(edited.pixels(0).unwrap(), &[7, 9]);
    let split = image_fallout::frm::split(&a).unwrap();
    let combined = image_fallout::frm::combine(&split.map(Some)).unwrap();
    assert_eq!(combined.direction_x, a.direction_x);
    assert_eq!(combined.frames[0].pixels, a.frames[0].pixels);
}

#[test]
fn recognizable_damage_opens_without_allocating_pixels() {
    assert!(Frm::open(vec![0, 0, 0, 3]).is_err());
    let short = Frm::open(vec![0, 0, 0, 4]).unwrap();
    assert!(!short.diagnostics.is_empty());
    let mut huge = frm();
    huge[62..66].fill(255);
    let doc = Frm::open(huge).unwrap();
    assert!(doc.pixels(0).is_err());
    assert!(doc.animation().is_err());
    let p = Pal::open(vec![0; 7], true).unwrap();
    assert!(p.palette().is_none());
    assert!(p.encode().is_ok());
    assert!(Pal::open(vec![0; 7], false).is_err());
}
