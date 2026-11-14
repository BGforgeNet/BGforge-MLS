//! Direction confidence and multipart cycle-table interpretation.

use image_core::animation_set::Facing;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const IE8: [Facing; 8] = [
    Facing::S,
    Facing::Sw,
    Facing::W,
    Facing::Nw,
    Facing::N,
    Facing::Ne,
    Facing::E,
    Facing::Se,
];
pub const IE9: [Facing; 9] = [
    Facing::S,
    Facing::Ssw,
    Facing::Sw,
    Facing::Wsw,
    Facing::W,
    Facing::Wnw,
    Facing::Nw,
    Facing::Nnw,
    Facing::N,
];
pub const IE16: [Facing; 16] = [
    Facing::S,
    Facing::Ssw,
    Facing::Sw,
    Facing::Wsw,
    Facing::W,
    Facing::Wnw,
    Facing::Nw,
    Facing::Nnw,
    Facing::N,
    Facing::Nne,
    Facing::Ne,
    Facing::Ene,
    Facing::E,
    Facing::Ese,
    Facing::Se,
    Facing::Sse,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sequence {
    pub frame_refs: Vec<i64>,
    pub facing: Facing,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slot {
    pub seq_index: usize,
    pub facing: Facing,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Analysis {
    pub groups: Vec<Vec<Slot>>,
    pub scheme: &'static str,
    pub detected: bool,
}

#[must_use]
pub fn facings(stride: usize, coarse: bool) -> Vec<Facing> {
    match stride {
        8 => IE8.to_vec(),
        9 => IE9.to_vec(),
        16 if coarse => IE8.iter().flat_map(|&f| [f, f]).collect(),
        16 => IE16.to_vec(),
        _ => Vec::new(),
    }
}

fn real_refs(sequences: &[Sequence], count: usize) -> Vec<Vec<i64>> {
    sequences
        .iter()
        .map(|s| {
            s.frame_refs
                .iter()
                .copied()
                .filter(|&r| usize::try_from(r).is_ok_and(|i| i < count))
                .collect()
        })
        .collect()
}
fn uniformity(lengths: &[usize], stride: usize, arc: usize) -> f64 {
    let blocks = lengths.len() / stride;
    if blocks == 0 {
        return 0.0;
    }
    let uniform = lengths
        .chunks_exact(stride)
        .filter(|block| {
            let values = &block[..arc];
            values[0] > 0 && values.iter().max().copied().unwrap_or(0) - values.iter().min().copied().unwrap_or(0) <= 1
        })
        .count();
    uniform as f64 / blocks as f64
}
fn base_file(refs: &[Vec<i64>]) -> bool {
    if refs.is_empty() || !refs.len().is_multiple_of(8) {
        return false;
    }
    let mut fillers = BTreeSet::new();
    for block in refs.as_chunks::<8>().0 {
        if block[..5].iter().all(Vec::is_empty) {
            return false;
        }
        for east in &block[5..] {
            if let Some(first) = east.first() {
                if east.iter().any(|r| r != first) {
                    return false;
                }
                fillers.insert(first);
            }
        }
    }
    fillers.len() <= 1
}
fn partition(facings: &[Facing], lengths: &[usize], arc: usize) -> Vec<Vec<Slot>> {
    lengths
        .chunks(facings.len())
        .enumerate()
        .map(|(band, lengths)| {
            lengths
                .iter()
                .enumerate()
                .filter_map(|(slot, &length)| {
                    (length > 0 && slot < arc).then_some(Slot {
                        seq_index: band * facings.len() + slot,
                        facing: facings[slot],
                    })
                })
                .collect()
        })
        .collect()
}

#[must_use]
pub fn interpret(sequences: &[Sequence], frame_count: usize) -> Option<Analysis> {
    if sequences.is_empty() || sequences.iter().any(|s| s.facing != Facing::None) {
        return None;
    }
    let refs = real_refs(sequences, frame_count);
    let lengths: Vec<_> = refs.iter().map(Vec::len).collect();
    let count = sequences.len();
    let coarse = count.is_multiple_of(8);
    let fine = count.is_multiple_of(9);
    let stride = match (coarse, fine) {
        (false, false) if (5..8).contains(&count) => 8,
        (false, false) => return None,
        (true, false) => 8,
        (false, true) => 9,
        (true, true) => {
            let a = uniformity(&lengths, 8, 5);
            let b = uniformity(&lengths, 9, 9);
            if b > a || (b == a && a > 0.0 && !base_file(&refs)) {
                9
            } else {
                8
            }
        }
    };
    let detected = if stride == 8 {
        base_file(&refs)
    } else {
        uniformity(&lengths, 9, 9) == 1.0
    };
    let arc = if detected && stride == 8 { 5 } else { stride };
    Some(Analysis {
        groups: partition(&facings(stride, false), &lengths, arc),
        scheme: if stride == 8 { "ie8" } else { "ie9" },
        detected,
    })
}

#[must_use]
pub fn bands_of_stride(
    sequences: &[Sequence],
    frame_count: usize,
    stride: usize,
    coarse: bool,
) -> Option<Vec<Vec<Slot>>> {
    let facings = facings(stride, coarse);
    if sequences.is_empty() || facings.is_empty() {
        return None;
    }
    let refs = real_refs(sequences, frame_count);
    let lengths: Vec<_> = refs.iter().map(Vec::len).collect();
    let mut arc = stride;
    for slot in (0..stride).rev() {
        let padded = refs
            .chunks(stride)
            .all(|band| band.get(slot).is_none_or(|r| r.iter().all(|v| Some(v) == r.first())));
        if !padded {
            break;
        }
        arc = slot;
    }
    if arc == 0 {
        arc = stride;
    }
    Some(partition(&facings, &lengths, arc))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartTables {
    pub sequences: Vec<Sequence>,
    pub frame_count: usize,
    pub frame_areas: Vec<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedTables {
    pub sequences: Vec<Sequence>,
    pub frame_count: usize,
    pub holds_art: Vec<bool>,
    pub contributors: usize,
}

#[must_use]
pub fn draws_cycle(sequence: Option<&Sequence>) -> bool {
    sequence.is_some_and(|s| s.frame_refs.iter().any(|r| Some(r) != s.frame_refs.first()))
}
#[must_use]
pub fn cycle_holds_art(sequence: Option<&Sequence>, areas: &[usize]) -> bool {
    sequence.is_some_and(|s| {
        s.frame_refs.iter().any(|&r| {
            usize::try_from(r)
                .ok()
                .and_then(|i| areas.get(i))
                .is_some_and(|&a| a > 1)
        })
    })
}
#[must_use]
pub fn merge_parts(parts: &[PartTables]) -> Option<MergedTables> {
    let first = parts.first()?;
    let spine = parts.iter().fold(first, |longest, part| {
        if part.sequences.len() > longest.sequences.len() {
            part
        } else {
            longest
        }
    });
    let mut contributors = BTreeSet::new();
    let sequences = spine
        .sequences
        .iter()
        .enumerate()
        .map(|(cycle, original)| {
            let drawn = parts.iter().position(|p| draws_cycle(p.sequences.get(cycle)));
            let holding = parts
                .iter()
                .position(|p| cycle_holds_art(p.sequences.get(cycle), &p.frame_areas));
            if let Some(at) = drawn.or(holding)
                && let Some(sequence) = parts[at].sequences.get(cycle)
            {
                contributors.insert(at);
                sequence.clone()
            } else {
                original.clone()
            }
        })
        .collect();
    Some(MergedTables {
        sequences,
        frame_count: parts.iter().map(|p| p.frame_count).max().unwrap_or(0),
        holds_art: (0..spine.sequences.len())
            .map(|cycle| {
                parts
                    .iter()
                    .any(|p| cycle_holds_art(p.sequences.get(cycle), &p.frame_areas))
            })
            .collect(),
        contributors: contributors.len(),
    })
}
