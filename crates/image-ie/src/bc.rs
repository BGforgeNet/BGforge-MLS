//! BC1 and BC3 blocks with rounded endpoint interpolation.
use image_core::{Error, pixel_count};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Bc1,
    Bc3,
}
impl Format {
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Bc1 => 8,
            Self::Bc3 => 16,
        }
    }
}
fn rgb565(v: u16) -> [u8; 4] {
    let r = ((v >> 11) & 31) as u8;
    let g = ((v >> 5) & 63) as u8;
    let b = (v & 31) as u8;
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2), 255]
}
fn rounded(a: u32, b: u32) -> u8 {
    ((a + b / 2) / b) as u8
}
fn colours(c0: u16, c1: u16, four: bool) -> [[u8; 4]; 4] {
    let a = rgb565(c0);
    let b = rgb565(c1);
    let mut p = [a, b, [0, 0, 0, 255], [0; 4]];
    for k in 0..3 {
        if four || c0 > c1 {
            p[2][k] = rounded(u32::from(a[k]) * 2 + u32::from(b[k]), 3);
            p[3][k] = rounded(u32::from(a[k]) + u32::from(b[k]) * 2, 3);
        } else {
            p[2][k] = rounded(u32::from(a[k]) + u32::from(b[k]), 2);
        }
    }
    if four || c0 > c1 {
        p[3][3] = 255;
    }
    p
}
fn alphas(a: u8, b: u8) -> [u8; 8] {
    let mut p = [a, b, 0, 0, 0, 0, 0, 255];
    let steps = if a > b { 7 } else { 5 };
    for i in 1..steps {
        p[i + 1] = rounded(
            u32::from(a) * (steps - i) as u32 + u32::from(b) * i as u32,
            steps as u32,
        );
    }
    p
}
pub fn decode_block(b: &[u8], format: Format) -> Result<[[u8; 4]; 16], Error> {
    if b.len() < format.block_bytes() {
        return Err(Error::Unreadable("BC block is truncated".into()));
    }
    let c = if format == Format::Bc3 { &b[8..] } else { b };
    let p = colours(
        u16::from_le_bytes([c[0], c[1]]),
        u16::from_le_bytes([c[2], c[3]]),
        format == Format::Bc3,
    );
    let indices = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
    let mut out = [[0; 4]; 16];
    for (i, pixel) in out.iter_mut().enumerate() {
        *pixel = p[((indices >> (i * 2)) & 3) as usize];
    }
    if format == Format::Bc3 {
        let a = alphas(b[0], b[1]);
        let indices = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
        for (i, pixel) in out.iter_mut().enumerate() {
            pixel[3] = a[((indices >> (i * 3)) & 7) as usize];
        }
    }
    Ok(out)
}
pub fn decode(b: &[u8], width: u32, height: u32, format: Format) -> Result<Vec<u8>, Error> {
    let area = pixel_count(width, height)?;
    let cols = width.div_ceil(4) as usize;
    let rows = height.div_ceil(4) as usize;
    let needed = cols
        .checked_mul(rows)
        .and_then(|n| n.checked_mul(format.block_bytes()))
        .ok_or(Error::TooLarge)?;
    if b.len() < needed {
        return Err(Error::Unreadable("BC texture data is truncated".into()));
    }
    let mut out = vec![0; area * 4];
    for by in 0..rows {
        for bx in 0..cols {
            let at = (by * cols + bx) * format.block_bytes();
            let pixels = decode_block(&b[at..at + format.block_bytes()], format)?;
            for py in 0..4 {
                for px in 0..4 {
                    let x = bx * 4 + px;
                    let y = by * 4 + py;
                    if x < width as usize && y < height as usize {
                        let at = (y * width as usize + x) * 4;
                        out[at..at + 4].copy_from_slice(&pixels[py * 4 + px]);
                    }
                }
            }
        }
    }
    Ok(out)
}
fn distance(a: &[u8; 4], b: &[u8; 4]) -> u32 {
    (0..3)
        .map(|k| {
            let d = i32::from(a[k]) - i32::from(b[k]);
            (d * d) as u32
        })
        .sum()
}
fn packed(c: [u8; 4]) -> u16 {
    (u16::from(c[0] >> 3) << 11) | (u16::from(c[1] >> 2) << 5) | u16::from(c[2] >> 3)
}
pub fn encode_bc3(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    let area = pixel_count(width, height)?;
    if width == 0 || height == 0 || rgba.len() != area * 4 {
        return Err(Error::Invalid("BC3 pixels do not match positive dimensions".into()));
    }
    let cols = width.div_ceil(4) as usize;
    let rows = height.div_ceil(4) as usize;
    let mut out = vec![0; cols * rows * 16];
    for by in 0..rows {
        for bx in 0..cols {
            let mut pixels = [[0; 4]; 16];
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let x = (bx * 4 + i % 4).min(width as usize - 1);
                let y = (by * 4 + i / 4).min(height as usize - 1);
                let at = (y * width as usize + x) * 4;
                pixel.copy_from_slice(&rgba[at..at + 4]);
            }
            let mut pair = (pixels[0], pixels[1]);
            let mut best = None;
            for (i, a) in pixels.iter().enumerate() {
                for b in &pixels[i + 1..] {
                    let d = distance(a, b);
                    if best.is_none_or(|v| d > v) {
                        best = Some(d);
                        pair = (*a, *b);
                    }
                }
            }
            let c0 = packed(pair.0).max(packed(pair.1));
            let c1 = packed(pair.0).min(packed(pair.1));
            let palette = colours(c0, c1, true);
            let a0 = pixels.iter().map(|p| p[3]).max().unwrap_or(0);
            let a1 = pixels.iter().map(|p| p[3]).min().unwrap_or(0);
            let ramp = alphas(a0, a1);
            let mut ci = 0_u32;
            let mut ai = 0_u64;
            for (i, pixel) in pixels.iter().enumerate() {
                let colour = (0..4).min_by_key(|&k| distance(&palette[k], pixel)).unwrap_or(0);
                let alpha = (0..8).min_by_key(|&k| ramp[k].abs_diff(pixel[3])).unwrap_or(0);
                ci |= (colour as u32) << (i * 2);
                ai |= (alpha as u64) << (i * 3);
            }
            let at = (by * cols + bx) * 16;
            out[at] = a0;
            out[at + 1] = a1;
            out[at + 2..at + 8].copy_from_slice(&ai.to_le_bytes()[..6]);
            out[at + 8..at + 10].copy_from_slice(&c0.to_le_bytes());
            out[at + 10..at + 12].copy_from_slice(&c1.to_le_bytes());
            out[at + 12..at + 16].copy_from_slice(&ci.to_le_bytes());
        }
    }
    Ok(out)
}
