//! BAM pair composition with explicit eight-direction block ownership.
use image_core::{Animation, Error};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocks {
    pub stride: usize,
    pub base_slots: usize,
}
impl Default for Blocks {
    fn default() -> Self {
        Self {
            stride: 8,
            base_slots: 5,
        }
    }
}

fn valid(refs: &[usize], count: usize) -> impl Iterator<Item = usize> + '_ {
    refs.iter().copied().filter(move |&i| i < count)
}
pub fn combine(
    base: &Animation,
    east: &Animation,
    base_transparent: u8,
    east_transparent: u8,
) -> Result<Animation, Error> {
    let n = base.sequences.len();
    if n == 0
        || !n.is_multiple_of(8)
        || n != east.sequences.len()
        || base.palette != east.palette
        || base_transparent != east_transparent
    {
        return Err(Error::Invalid("BAM documents do not form a compatible pair".into()));
    }
    let mut filler = None;
    for band in base.sequences.as_chunks::<8>().0 {
        if !band[..5].iter().any(|s| valid(s, base.frames.len()).next().is_some()) {
            return Err(Error::Invalid("BAM base block has no west arc".into()));
        }
        for seq in &band[5..] {
            let mut refs = valid(seq, base.frames.len());
            if let Some(first) = refs.next() {
                if refs.any(|i| i != first) || filler.is_some_and(|i| i != first) {
                    return Err(Error::Invalid("BAM base east arc is not a dummy".into()));
                }
                filler = Some(first);
            }
        }
    }
    if !east
        .sequences
        .iter()
        .enumerate()
        .any(|(i, s)| i % 8 >= 5 && valid(s, east.frames.len()).next().is_some())
    {
        return Err(Error::Invalid("BAM companion contributes no east arc".into()));
    }
    let mut out = base.clone();
    let offset = out.frames.len();
    out.frames.extend_from_slice(&east.frames);
    out.sequences = base
        .sequences
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i % 8 < 5 {
                valid(s, offset).collect()
            } else {
                valid(&east.sequences[i], east.frames.len())
                    .map(|r| r + offset)
                    .collect()
            }
        })
        .collect();
    out.validate()?;
    Ok(out)
}
pub fn split(a: &Animation, blocks: Blocks) -> Result<(Animation, Animation), Error> {
    let (base, east) = split_mapped(a, blocks)?;
    Ok((base.animation, east.animation))
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub animation: Animation,
    pub sources: Vec<usize>,
}
pub fn split_mapped(a: &Animation, blocks: Blocks) -> Result<(Part, Part), Error> {
    if blocks.stride == 0
        || blocks.base_slots == 0
        || blocks.base_slots >= blocks.stride
        || a.sequences.is_empty()
        || !a.sequences.len().is_multiple_of(blocks.stride)
    {
        return Err(Error::Invalid("BAM cycles do not form direction blocks".into()));
    }
    Ok((side(a, blocks, true), side(a, blocks, false)))
}
fn side(a: &Animation, blocks: Blocks, base: bool) -> Part {
    let mut out = Animation {
        frames: Vec::new(),
        sequences: Vec::new(),
        ..a.clone()
    };
    let mut remap = BTreeMap::new();
    let mut sources = Vec::new();
    for (i, seq) in a.sequences.iter().enumerate() {
        let keep = (i % blocks.stride < blocks.base_slots) == base;
        let refs = if keep {
            valid(seq, a.frames.len())
                .map(|r| {
                    *remap.entry(r).or_insert_with(|| {
                        let mapped = out.frames.len();
                        out.frames.push(a.frames[r].clone());
                        sources.push(r);
                        mapped
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        out.sequences.push(refs);
    }
    Part {
        animation: out,
        sources,
    }
}
