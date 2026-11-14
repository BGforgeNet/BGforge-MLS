//! Set stances from declared members, cycle tables and block layouts.

use crate::{
    animation_directions::{self as directions, PartTables, Slot},
    animation_groups,
    animation_index::{self, AnimationSet},
    animation_members::{self, Member},
};
use image_core::{
    Error,
    animation_set::{ActionRef, Facing},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileBands {
    pub bands: Vec<Vec<Slot>>,
    pub art_cycles: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    pub confidence: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stance {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reversed: Option<bool>,
    pub action: ActionRef,
    pub resref: String,
    pub parts: Vec<String>,
    pub band: usize,
    pub slots: Vec<Slot>,
    pub confidence: &'static str,
}

#[must_use]
pub fn file_bands(
    parts: &[PartTables],
    stride: Option<usize>,
    coarse: bool,
    overlaying: Option<&FileBands>,
) -> Option<FileBands> {
    let merged = directions::merge_parts(parts)?;
    let art_cycles = |bands: &[Vec<Slot>]| {
        bands
            .iter()
            .map(|slots| {
                slots
                    .iter()
                    .filter(|slot| merged.holds_art.get(slot.seq_index) == Some(&true))
                    .count()
            })
            .collect()
    };
    if let Some(base) = overlaying {
        let bands: Vec<_> = base
            .bands
            .iter()
            .filter(|slots| slots.iter().all(|slot| slot.seq_index < merged.sequences.len()))
            .cloned()
            .collect();
        return Some(FileBands {
            art_cycles: art_cycles(&bands),
            bands,
            scheme: base.scheme.clone(),
            confidence: base.confidence,
        });
    }
    if let Some(stride) = stride {
        let bands = directions::bands_of_stride(&merged.sequences, merged.frame_count, stride, coarse)?;
        return Some(FileBands {
            art_cycles: art_cycles(&bands),
            bands,
            scheme: (stride == 8).then(|| "ie8".into()),
            confidence: "declared",
        });
    }
    if let Some(analysis) = directions::interpret(&merged.sequences, merged.frame_count) {
        return Some(FileBands {
            art_cycles: art_cycles(&analysis.groups),
            bands: analysis.groups,
            scheme: Some(analysis.scheme.into()),
            confidence: if analysis.detected || merged.contributors > 1 {
                "declared"
            } else {
                "inferred"
            },
        });
    }
    let slots: Vec<_> = merged
        .holds_art
        .iter()
        .enumerate()
        .filter_map(|(seq_index, &holds)| {
            holds.then_some(Slot {
                seq_index,
                facing: Facing::None,
            })
        })
        .collect();
    Some(FileBands {
        art_cycles: vec![slots.len()],
        bands: vec![slots],
        scheme: None,
        confidence: "inferred",
    })
}

fn block_scheme<'a>(file: &'a FileBands, section: Option<&str>) -> Option<&'a str> {
    if file.bands.iter().all(|band| band.len() == 1) {
        return Some("ie1");
    }
    file.scheme
        .as_deref()
        .or_else(|| (animation_index::declared_stride(section) == Some(16)).then_some("ie16"))
}
fn band_label(member: &Member, name: Option<&str>, band: usize, count: usize) -> String {
    if let Some(name) = name {
        return member
            .layer
            .as_ref()
            .map_or_else(|| name.into(), |layer| format!("{name} ({layer})"));
    }
    if count == 1 {
        member.name.clone()
    } else {
        format!("{} - group {}", member.label, band + 1)
    }
}

pub fn stances(
    set: &AnimationSet,
    armour: i64,
    exists: &dyn Fn(&str) -> bool,
    tables: &BTreeMap<String, PartTables>,
) -> Result<Vec<Stance>, Error> {
    let members: Vec<_> = animation_members::set_members(set, armour, exists)
        .into_iter()
        .filter(|m| m.action.id != image_core::animation_set::ActionId::Paperdoll)
        .collect();
    let claimed: BTreeSet<_> = members.iter().filter_map(|m| m.own_band).collect();
    let mut banded: BTreeMap<String, FileBands> = BTreeMap::new();
    let mut result = Vec::new();
    for member in members {
        let parts: Vec<_> = member
            .parts
            .iter()
            .filter_map(|part| tables.get(part).cloned())
            .collect();
        let overlaying = member.overlays.as_ref().and_then(|base| banded.get(base));
        let Some(file) = file_bands(
            &parts,
            set.band_stride.map(usize::from),
            set.coarse_bands == Some(true),
            overlaying,
        ) else {
            continue;
        };
        let groups = animation_groups::groups(
            &[&member.resref, &member.label],
            file.bands.len(),
            block_scheme(&file, set.section.as_deref()),
            set.section.as_deref(),
        )?;
        let drawn = |band| file.art_cycles.get(band).copied().unwrap_or(0) > 0;
        let own = member.own_band.filter(|&band| drawn(band));
        for (band, slots) in file.bands.iter().enumerate() {
            let group = groups.and_then(|groups| groups.get(band));
            if slots.is_empty() || !drawn(band) || group.is_some_and(|g| g.unused == Some(true)) {
                continue;
            }
            if own.is_some_and(|own| band != own) && claimed.contains(&band) {
                continue;
            }
            if member.own_band.is_some()
                && own.is_none()
                && claimed.contains(&band)
                && slots.len() > 1
                && file.art_cycles[band] == 1
            {
                continue;
            }
            let sequences = group.map(animation_groups::sequences).unwrap_or_default();
            let rows: Vec<_> = if sequences.is_empty() {
                vec![None]
            } else {
                sequences.iter().map(Some).collect()
            };
            for sequence in rows {
                let action = sequence.and_then(|seq| seq.id).map_or_else(
                    || member.action.clone(),
                    |id| ActionRef {
                        scheme: member.action.scheme,
                        id,
                        code: member.action.code.clone(),
                        detail: sequence.and_then(|seq| seq.detail.clone()),
                    },
                );
                result.push(Stance {
                    label: band_label(&member, sequence.map(|seq| seq.name.as_str()), band, file.bands.len()),
                    code: sequence.map(|seq| seq.code.clone()),
                    reversed: sequence.and_then(|seq| seq.reversed),
                    action,
                    resref: member.resref.clone(),
                    parts: member.parts.clone(),
                    band,
                    slots: slots.clone(),
                    confidence: file.confidence,
                });
            }
        }
        banded.insert(member.resref, file);
    }
    Ok(result)
}
