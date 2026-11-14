//! One owned binary packet per selected frame batch.
use crate::{ColourModel, Error, Frame, MAX_INFLATED_BYTES, Palette};
pub const SPEC: &str = include_str!("../spec/packet.json");
pub const HEADER: usize = 32;
pub const RECORD: usize = 40;
#[derive(Debug, Clone, Copy)]
pub struct PacketFrame<'a> {
    pub index: u32,
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub pixels: &'a [u8],
    pub model: ColourModel,
    pub anchor_x2: i32,
    pub anchor_y: i32,
    pub readable: bool,
}
impl<'a> From<&'a Frame> for PacketFrame<'a> {
    fn from(f: &'a Frame) -> Self {
        Self {
            index: 0,
            width: f.width,
            height: f.height,
            offset_x: f.offset_x,
            offset_y: f.offset_y,
            pixels: &f.pixels,
            model: ColourModel::Indexed,
            anchor_x2: 0,
            anchor_y: 0,
            readable: true,
        }
    }
}
fn word(out: &mut Vec<u8>, n: usize) -> Result<(), Error> {
    out.extend(u32::try_from(n).map_err(|_| Error::TooLarge)?.to_le_bytes());
    Ok(())
}
pub fn pack(
    frames: &[PacketFrame<'_>],
    palette: Option<&Palette>,
    revision: u32,
    known_revision: u32,
) -> Result<Vec<u8>, Error> {
    let palette = palette.filter(|_| revision != known_revision);
    let palette_size = if palette.is_some() { 1024 } else { 0 };
    let payload = frames
        .len()
        .checked_mul(RECORD)
        .and_then(|n| n.checked_add(HEADER + palette_size))
        .filter(|&n| n <= MAX_INFLATED_BYTES)
        .ok_or(Error::TooLarge)?;
    let total = frames.iter().filter(|f| f.readable).try_fold(payload, |n, f| {
        n.checked_add(f.pixels.len())
            .filter(|&n| n <= MAX_INFLATED_BYTES)
            .ok_or(Error::TooLarge)
    })?;
    let mut out = Vec::with_capacity(total);
    out.extend(b"IMG1");
    out.extend(1_u32.to_le_bytes());
    word(&mut out, frames.len())?;
    word(&mut out, RECORD)?;
    out.extend(revision.to_le_bytes());
    word(&mut out, palette_size)?;
    word(&mut out, payload)?;
    word(&mut out, total)?;
    let mut cursor = payload;
    for f in frames {
        out.extend(f.index.to_le_bytes());
        out.extend(f.width.to_le_bytes());
        out.extend(f.height.to_le_bytes());
        out.extend(f.offset_x.to_le_bytes());
        out.extend(f.offset_y.to_le_bytes());
        out.extend(f.anchor_x2.to_le_bytes());
        out.extend(f.anchor_y.to_le_bytes());
        word(&mut out, if f.readable { f.model.stride() } else { 0 })?;
        word(&mut out, cursor)?;
        let n = if f.readable { f.pixels.len() } else { 0 };
        word(&mut out, n)?;
        cursor += n;
    }
    if let Some(palette) = palette {
        for c in palette {
            out.extend(c);
        }
    }
    for f in frames.iter().filter(|f| f.readable) {
        out.extend(f.pixels);
    }
    Ok(out)
}
