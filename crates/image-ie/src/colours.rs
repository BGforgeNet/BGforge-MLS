//! Seven IE creature colour ranges and install-supplied gradient tables.
use image_core::{Error, Palette};

pub const SPEC: &str = include_str!("../spec/creature-colours.json");
pub const RANGES: [&str; 7] = ["metal", "minor", "major", "skin", "leather", "armor", "hair"];
pub type Gradient = [[u8; 4]; 12];

pub fn gradients(bmp: &[u8]) -> Result<Vec<Gradient>, Error> {
    let image = crate::bmp::Bmp::open(bmp.to_vec())?.decode()?;
    if image.width < 12 {
        return Err(Error::Invalid(
            "Creature gradient table needs at least 12 columns".into(),
        ));
    }
    let width = usize::try_from(image.width).map_err(|_| Error::TooLarge)?;
    let height = usize::try_from(image.height).map_err(|_| Error::TooLarge)?;
    Ok((0..height)
        .map(|y| {
            std::array::from_fn(|x| {
                let at = (y * width + x) * 4;
                [
                    image.pixels[at],
                    image.pixels[at + 1],
                    image.pixels[at + 2],
                    image.pixels[at + 3],
                ]
            })
        })
        .collect())
}

pub fn apply(palette: &Palette, table: &[Gradient], colors: &[u8; 7]) -> Palette {
    let mut out = *palette;
    for (range, &color) in colors.iter().enumerate() {
        if let Some(gradient) = table.get(usize::from(color)).or_else(|| table.first()) {
            out[4 + range * 12..4 + (range + 1) * 12].copy_from_slice(gradient);
        }
    }
    for (at, from) in [
        (0x58, 1),
        (0x60, 2),
        (0x68, 1),
        (0x70, 0),
        (0x78, 4),
        (0x80, 4),
        (0x88, 1),
        (0x90, 4),
        (0x98, 4),
        (0xa0, 4),
        (0xb0, 3),
        (0xb8, 4),
        (0xc0, 4),
        (0xc8, 4),
        (0xd0, 4),
        (0xd8, 4),
        (0xe0, 4),
        (0xe8, 4),
        (0xf0, 4),
        (0xf8, 4),
    ] {
        out.copy_within(5 + from * 12..13 + from * 12, at);
    }
    out[1] = [0, 0, 0, 255];
    out
}
