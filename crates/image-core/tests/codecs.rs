use image_core::{
    ColourModel, Frame,
    packet::{PacketFrame, pack},
    png::{Png, encode, encode_apng},
};

fn frame() -> Frame {
    Frame {
        width: 2,
        height: 1,
        offset_x: -3,
        offset_y: 7,
        pixels: vec![1, 2],
    }
}
#[test]
fn indexed_png_retains_samples_palette_and_alpha() {
    let mut palette = [[0, 0, 0, 255]; 256];
    palette[1] = [10, 20, 30, 0];
    let raw = encode(&frame(), ColourModel::Indexed, Some(&palette)).unwrap();
    let p = Png::open(raw.clone()).unwrap();
    assert!(p.diagnostics.is_empty());
    let decoded = p.decode().unwrap();
    assert_eq!(decoded.frame.pixels, [1, 2]);
    assert_eq!(decoded.palette.unwrap(), palette);
    assert_eq!(p.original(), raw);
    let apng = encode_apng(&[frame(), frame()], ColourModel::Indexed, Some(&palette), 10).unwrap();
    assert_eq!(Png::open(apng.clone()).unwrap().decode().unwrap().frame.pixels, [1, 2]);
    assert!(apng.windows(4).any(|s| s == b"fdAT"));
}
#[test]
fn rgba_png_and_recognizable_damage() {
    let f = Frame {
        pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
        ..frame()
    };
    let bytes = encode(&f, ColourModel::Rgba, None).unwrap();
    assert_eq!(Png::open(bytes).unwrap().decode().unwrap().frame.pixels, f.pixels);
    let p = Png::open(vec![137, 80, 78, 71, 13, 10, 26, 10]).unwrap();
    assert!(!p.diagnostics.is_empty());
    assert!(p.decode().is_err());
    assert!(Png::open(vec![0; 8]).is_err());
}
#[test]
fn packet_is_one_owned_buffer_with_revision_suppression() {
    let f = frame();
    let p = [[0, 0, 0, 255]; 256];
    let batch = [PacketFrame {
        index: 4,
        model: ColourModel::Indexed,
        anchor_x2: -2,
        anchor_y: 0,
        readable: true,
        ..PacketFrame::from(&f)
    }];
    let packet = pack(&batch, Some(&p), 1, 0).unwrap();
    assert_eq!(&packet[..4], b"IMG1");
    assert_eq!(&packet[72..76], &[0, 0, 0, 255]);
    assert_eq!(&packet[1096..], &[1, 2]);
    let no_palette = pack(&batch, Some(&p), 1, 1).unwrap();
    assert_eq!(no_palette.len(), 74);
    assert_eq!(&no_palette[72..], &[1, 2]);
}

#[test]
fn independent_stored_png_vector() {
    let hex = include_str!("fixtures/rgba-stored.png.hex").trim();
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let doc = Png::open(bytes).unwrap();
    assert!(doc.diagnostics.is_empty());
    assert_eq!(doc.decode().unwrap().frame.pixels, [1, 2, 3, 4]);
}
