//! BAM v2 tables, selected frame composition and explicit page allocation.
use crate::{
    bytes::{i16_at, range, u16_at, u32_at},
    pvrz::{self, Texture},
};
use image_core::{Animation, ColourModel, Diagnostic, Error, Frame, MAX_ANIMATION_PIXELS, pixel_count};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SPEC: &str = include_str!("../spec/bam-v2.json");
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Block {
    pub page: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub width: u32,
    pub height: u32,
    pub target_x: u32,
    pub target_y: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub width: u16,
    pub height: u16,
    pub center_x: i16,
    pub center_y: i16,
    pub block_start: u16,
    pub block_count: u16,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cycle {
    pub frame_count: u16,
    pub frame_start: u16,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BamV2 {
    original: Vec<u8>,
    pub frames: Vec<Entry>,
    pub cycles: Vec<Cycle>,
    pub blocks: Vec<Block>,
    pub diagnostics: Vec<Diagnostic>,
    readable: Vec<bool>,
}
impl BamV2 {
    pub fn open(original: Vec<u8>) -> Result<Self, Error> {
        if !original.starts_with(b"BAM V2  ") {
            return Err(Error::NotFormat);
        }
        let mut d = Self {
            original,
            frames: Vec::new(),
            cycles: Vec::new(),
            blocks: Vec::new(),
            diagnostics: Vec::new(),
            readable: Vec::new(),
        };
        d.read();
        Ok(d)
    }
    fn issue(&mut self, code: &'static str, frame: Option<usize>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(code, frame, message));
    }
    fn read(&mut self) {
        if self.original.len() < 32 {
            self.issue("truncated-header", None, "BAM v2 header is truncated");
            return;
        }
        let table = |count_at, offset_at, size| {
            let count = u32_at(&self.original, count_at) as usize;
            let offset = u32_at(&self.original, offset_at) as usize;
            let available = self.original.len().saturating_sub(offset) / size;
            (count, offset, count.min(available))
        };
        let (nf, fo, af) = table(8, 20, 12);
        let (nc, co, ac) = table(12, 24, 4);
        let (nb, bo, ab) = table(16, 28, 28);
        if af != nf {
            self.issue("frame-table", None, "BAM v2 frame table is truncated");
        }
        if ac != nc {
            self.issue("cycle-table", None, "BAM v2 cycle table is truncated");
        }
        if ab != nb {
            self.issue("block-table", None, "BAM v2 block table is truncated");
        }
        let mut total = 0_usize;
        for i in 0..af {
            let at = fo + i * 12;
            let b = &self.original;
            let entry = Entry {
                width: u16_at(b, at),
                height: u16_at(b, at + 2),
                center_x: i16_at(b, at + 4),
                center_y: i16_at(b, at + 6),
                block_start: u16_at(b, at + 8),
                block_count: u16_at(b, at + 10),
            };
            let area = usize::from(entry.width) * usize::from(entry.height);
            let valid = pixel_count(u32::from(entry.width), u32::from(entry.height)).is_ok();
            let blocks_valid = usize::from(entry.block_start) + usize::from(entry.block_count) <= ab;
            if !valid {
                self.issue("frame-limit", Some(i), "BAM v2 frame exceeds the pixel limit");
            }
            if !blocks_valid {
                self.issue("frame-blocks", Some(i), "BAM v2 frame block range is truncated");
            }
            total = total.saturating_add(area);
            self.frames.push(entry);
            self.readable.push(valid && blocks_valid);
        }
        if total > MAX_ANIMATION_PIXELS {
            self.issue(
                "animation-limit",
                None,
                "BAM v2 declared pixels exceed the animation limit",
            );
            self.readable.fill(false);
        }
        for i in 0..ac {
            let at = co + i * 4;
            let cycle = Cycle {
                frame_count: u16_at(&self.original, at),
                frame_start: u16_at(&self.original, at + 2),
            };
            if cycle.frame_count > 0 && usize::from(cycle.frame_start) + usize::from(cycle.frame_count) > af {
                self.issue(
                    "cycle-frames",
                    None,
                    format!("BAM v2 cycle {i} references absent frames"),
                );
            }
            self.cycles.push(cycle);
        }
        for i in 0..ab {
            let at = bo + i * 28;
            let b = &self.original;
            self.blocks.push(Block {
                page: u32_at(b, at),
                source_x: u32_at(b, at + 4),
                source_y: u32_at(b, at + 8),
                width: u32_at(b, at + 12),
                height: u32_at(b, at + 16),
                target_x: u32_at(b, at + 20),
                target_y: u32_at(b, at + 24),
            });
        }
    }
    pub fn bytes(&self) -> &[u8] {
        &self.original
    }
    pub fn required_pages(&self, indices: Option<&[usize]>) -> Vec<u32> {
        let mut pages = BTreeSet::new();
        if let Some(indices) = indices {
            for &i in indices {
                if let Some(f) = self.frames.get(i) {
                    for b in self.frame_blocks(f) {
                        pages.insert(b.page);
                    }
                }
            }
        } else {
            pages.extend(self.blocks.iter().map(|b| b.page));
        }
        pages.into_iter().collect()
    }
    pub fn frame_blocks(&self, f: &Entry) -> &[Block] {
        let start = usize::from(f.block_start).min(self.blocks.len());
        let end = (usize::from(f.block_start) + usize::from(f.block_count)).min(self.blocks.len());
        &self.blocks[start..end]
    }
    pub fn readable(&self, index: usize) -> bool {
        self.readable.get(index).copied().unwrap_or(false)
    }
    pub fn decode(&mut self, index: usize, pages: &BTreeMap<u32, Texture>) -> Result<Frame, Error> {
        let page_area = pages.values().try_fold(0_usize, |total, p| {
            let area = pixel_count(p.width, p.height)?;
            if area.checked_mul(4) != Some(p.rgba.len()) {
                return Err(Error::Invalid("Page pixels do not match dimensions".into()));
            }
            total
                .checked_add(area)
                .filter(|&n| n <= MAX_ANIMATION_PIXELS)
                .ok_or(Error::TooLarge)
        })?;
        let _ = page_area;
        if !self.readable(index) {
            return Err(Error::Unreadable("BAM v2 frame is unreadable".into()));
        }
        let f = &self.frames[index];
        let mut out = Frame {
            width: u32::from(f.width),
            height: u32::from(f.height),
            offset_x: i32::from(f.center_x),
            offset_y: i32::from(f.center_y),
            pixels: vec![0; usize::from(f.width) * usize::from(f.height) * 4],
        };
        let blocks = self.frame_blocks(f).to_vec();
        let mut unreadable = false;
        for b in blocks {
            let Some(page) = pages.get(&b.page) else {
                self.issue(
                    "missing-page",
                    Some(index),
                    format!("PVRZ page {} is unavailable", b.page),
                );
                unreadable = true;
                continue;
            };
            if b.source_x.checked_add(b.width).is_none_or(|n| n > page.width)
                || b.source_y.checked_add(b.height).is_none_or(|n| n > page.height)
            {
                self.issue(
                    "source-rectangle",
                    Some(index),
                    format!("BAM v2 block exceeds PVRZ page {}", b.page),
                );
                unreadable = true;
                continue;
            }
            let width = b.width.min(out.width.saturating_sub(b.target_x)) as usize;
            let height = b.height.min(out.height.saturating_sub(b.target_y)) as usize;
            if width == 0 {
                continue;
            }
            for y in 0..height {
                let from = ((b.source_y as usize + y) * page.width as usize + b.source_x as usize) * 4;
                let to = ((b.target_y as usize + y) * out.width as usize + b.target_x as usize) * 4;
                out.pixels[to..to + width * 4].copy_from_slice(&page.rgba[from..from + width * 4]);
            }
        }
        if unreadable {
            return Err(Error::Unreadable("BAM v2 source pixels are unreadable".into()));
        }
        Ok(out)
    }
}
#[derive(Debug, Clone, Default)]
pub struct WriteOptions {
    pub base_page: Option<u32>,
    pub source_blocks: Option<Vec<Vec<Block>>>,
    /// With source_blocks, select frames whose pixels still match. Omission retains all.
    pub retained_frames: Option<Vec<bool>>,
}
#[derive(Debug)]
pub struct Output {
    pub bam: Vec<u8>,
    pub pages: BTreeMap<u32, Vec<u8>>,
}
pub fn encode(a: &Animation, options: WriteOptions) -> Result<Output, Error> {
    a.validate()?;
    if a.model != ColourModel::Rgba {
        return Err(Error::Invalid("BAM v2 requires RGBA pixels".into()));
    }
    for f in &a.frames {
        u16::try_from(f.width).map_err(|_| Error::TooLarge)?;
        u16::try_from(f.height).map_err(|_| Error::TooLarge)?;
        i16::try_from(f.offset_x).map_err(|_| Error::TooLarge)?;
        i16::try_from(f.offset_y).map_err(|_| Error::TooLarge)?;
    }
    for s in &a.sequences {
        let first = s.first().copied().unwrap_or(0);
        u16::try_from(first).map_err(|_| Error::TooLarge)?;
        u16::try_from(s.len()).map_err(|_| Error::TooLarge)?;
        if s.iter().enumerate().any(|(i, &r)| r != first + i) {
            return Err(Error::Invalid("BAM v2 cycle references non-contiguous frames".into()));
        }
    }
    let mut ranges = Vec::new();
    let mut blocks = Vec::new();
    let mut pages = BTreeMap::new();
    let retained = options.source_blocks;
    if let Some(retained) = &retained
        && retained.len() != a.frames.len()
    {
        return Err(Error::Invalid("BAM v2 source block count differs from frames".into()));
    }
    if options
        .retained_frames
        .as_ref()
        .is_some_and(|mask| retained.is_none() || mask.len() != a.frames.len())
    {
        return Err(Error::Invalid(
            "BAM v2 retained frame mask requires matching source blocks".into(),
        ));
    }
    let keep = |index: usize| retained.is_some() && options.retained_frames.as_ref().is_none_or(|mask| mask[index]);
    let needs_encode = (0..a.frames.len()).any(|i| !keep(i));
    let base = if needs_encode {
        options
            .base_page
            .ok_or_else(|| Error::Invalid("Edited BAM v2 requires an explicit basePage allocation".into()))?
    } else {
        0
    };
    let mut canvas = if needs_encode {
        vec![0; 1024 * 1024 * 4]
    } else {
        Vec::new()
    };
    let (mut page, mut x, mut y, mut shelf, mut used) = (base, 0_u32, 0_u32, 0_u32, false);
    for (index, f) in a.frames.iter().enumerate() {
        if keep(index) {
            let own = &retained
                .as_ref()
                .ok_or_else(|| Error::Invalid("Missing source blocks".into()))?[index];
            u16::try_from(blocks.len()).map_err(|_| Error::TooLarge)?;
            u16::try_from(own.len()).map_err(|_| Error::TooLarge)?;
            for b in own {
                b.source_x.checked_add(b.width).ok_or(Error::TooLarge)?;
                b.source_y.checked_add(b.height).ok_or(Error::TooLarge)?;
                if b.target_x.checked_add(b.width).is_none_or(|n| n > f.width)
                    || b.target_y.checked_add(b.height).is_none_or(|n| n > f.height)
                {
                    return Err(Error::Invalid("BAM v2 output block exceeds its frame".into()));
                }
            }
            ranges.push((blocks.len(), own.len()));
            blocks.extend_from_slice(own);
        } else {
            if f.width > 1024 || f.height > 1024 {
                return Err(Error::Invalid("BAM v2 frame exceeds the 1024x1024 page size".into()));
            }
            u16::try_from(blocks.len()).map_err(|_| Error::TooLarge)?;
            if x + f.width > 1024 {
                x = 0;
                y += shelf;
                shelf = 0;
            }
            if y + f.height > 1024 {
                if used {
                    pages.insert(page, pvrz::encode(1024, 1024, &canvas)?);
                }
                page = page.checked_add(1).ok_or(Error::TooLarge)?;
                canvas.fill(0);
                x = 0;
                y = 0;
                shelf = 0;
            }
            for row in 0..f.height as usize {
                let from = row * f.width as usize * 4;
                let to = ((y as usize + row) * 1024 + x as usize) * 4;
                if !range(&canvas, to, f.width as usize * 4) {
                    return Err(Error::TooLarge);
                }
                canvas[to..to + f.width as usize * 4].copy_from_slice(&f.pixels[from..from + f.width as usize * 4]);
            }
            ranges.push((blocks.len(), 1));
            blocks.push(Block {
                page,
                source_x: x,
                source_y: y,
                width: f.width,
                height: f.height,
                target_x: 0,
                target_y: 0,
            });
            used = true;
            x += f.width;
            shelf = shelf.max(f.height);
        }
    }
    if used {
        pages.insert(page, pvrz::encode(1024, 1024, &canvas)?);
    }
    if retained.as_ref().is_some_and(|frames| {
        frames
            .iter()
            .enumerate()
            .any(|(i, own)| keep(i) && own.iter().any(|b| pages.contains_key(&b.page)))
    }) {
        return Err(Error::Invalid("BAM v2 page allocation overlaps retained pages".into()));
    }
    let fo = 32_usize;
    let co = fo
        .checked_add(a.frames.len().checked_mul(12).ok_or(Error::TooLarge)?)
        .ok_or(Error::TooLarge)?;
    let bo = co
        .checked_add(a.sequences.len().checked_mul(4).ok_or(Error::TooLarge)?)
        .ok_or(Error::TooLarge)?;
    let total = bo
        .checked_add(blocks.len().checked_mul(28).ok_or(Error::TooLarge)?)
        .filter(|&n| n <= image_core::MAX_INFLATED_BYTES)
        .ok_or(Error::TooLarge)?;
    let mut out = vec![0; total];
    out[..8].copy_from_slice(b"BAM V2  ");
    for (at, n) in [
        (8, a.frames.len()),
        (12, a.sequences.len()),
        (16, blocks.len()),
        (20, fo),
        (24, co),
        (28, bo),
    ] {
        out[at..at + 4].copy_from_slice(&u32::try_from(n).map_err(|_| Error::TooLarge)?.to_le_bytes());
    }
    for (i, f) in a.frames.iter().enumerate() {
        let at = fo + i * 12;
        for (delta, n) in [
            (0, f.width as usize),
            (2, f.height as usize),
            (8, ranges[i].0),
            (10, ranges[i].1),
        ] {
            out[at + delta..at + delta + 2]
                .copy_from_slice(&u16::try_from(n).map_err(|_| Error::TooLarge)?.to_le_bytes());
        }
        out[at + 4..at + 6].copy_from_slice(&(f.offset_x as i16).to_le_bytes());
        out[at + 6..at + 8].copy_from_slice(&(f.offset_y as i16).to_le_bytes());
    }
    for (i, s) in a.sequences.iter().enumerate() {
        let at = co + i * 4;
        out[at..at + 2].copy_from_slice(&(s.len() as u16).to_le_bytes());
        out[at + 2..at + 4].copy_from_slice(&(s.first().copied().unwrap_or(0) as u16).to_le_bytes());
    }
    for (i, b) in blocks.iter().enumerate() {
        for (k, n) in [
            b.page, b.source_x, b.source_y, b.width, b.height, b.target_x, b.target_y,
        ]
        .into_iter()
        .enumerate()
        {
            let at = bo + i * 28 + k * 4;
            out[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
    }
    Ok(Output { bam: out, pages })
}
