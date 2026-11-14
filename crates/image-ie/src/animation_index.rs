//! Animation identities and declarations, independent of install I/O and caches.

use crate::animation_ini;
use formats_ie::ids;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableAnimation {
    pub prefixes: Vec<String>,
    pub section: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paperdoll: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlays: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_bams: Option<bool>,
}
pub type Table = Vec<(i64, TableAnimation)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    Character,
    CharacterOld,
    Bare,
    Cycles,
    Quadrant,
    SplitCycles,
    Pieces,
    Actions,
    Mixed,
    ActionsOrCycles,
}

#[must_use]
pub fn layout_of(section: Option<&str>, split: Option<bool>) -> Option<Layout> {
    use Layout as L;
    Some(match section? {
        "character" => L::Character,
        "character_old" => L::CharacterOld,
        "town_static" | "flying" | "effect" => L::Bare,
        "monster_old"
        | "ambient"
        | "ambient_static"
        | "monster_layered"
        | "monster_layered_spell"
        | "monster_ankheg"
        | "monster_large"
        | "monster_large16" => L::Cycles,
        "monster_quadrant" => L::Quadrant,
        "multi_new" => L::Mixed,
        "monster_icewind" => L::ActionsOrCycles,
        "monster" => {
            if split == Some(true) {
                L::SplitCycles
            } else {
                L::Cycles
            }
        }
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Scheme {
    Character,
    Layout,
    Unimplemented { reason: String },
}
impl Scheme {
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Layout => "layout",
            Self::Unimplemented { .. } => "unimplemented",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationSet {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub prefix_by_armour: Vec<(i64, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paperdoll_prefix: Option<String>,
    pub scheme: Scheme,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub band_stride: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer_prefixes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coarse_bands: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_palette: Option<String>,
}

#[must_use]
pub fn declared_stride(section: Option<&str>) -> Option<u8> {
    match section? {
        "monster_quadrant" | "monster_large16" | "town_static" => Some(16),
        "character_old" => Some(8),
        _ => None,
    }
}

#[must_use]
pub fn coarse_bands(section: Option<&str>, path_smooth: Option<bool>) -> bool {
    matches!(section, Some("monster_quadrant" | "multi_new")) && path_smooth != Some(true)
}

#[must_use]
pub fn layer_prefixes(section: Option<&str>, resref: Option<&str>, overlays: &[String]) -> Vec<String> {
    let Some(prefix) = resref else { return Vec::new() };
    match section {
        Some("monster_ankheg") => vec![format!("{prefix}D")],
        Some("monster_layered_spell") => overlays.iter().map(|letter| format!("{prefix}{letter}")).collect(),
        _ => Vec::new(),
    }
}

/// Checked-in fallback data is read only for flavours that use it.
pub fn table_for_flavour(flavour: &str) -> Result<Option<Table>, serde_json::Error> {
    let data = match flavour {
        "bg2" | "tob" | "bgt" => include_str!("../spec/animation-bg2.json"),
        "bg1" | "totsc" | "bgee" | "sod" | "bg2ee" | "eet" => include_str!("../spec/animation-effects.json"),
        _ => return Ok(None),
    };
    let rows: Table = serde_json::from_str(data)?;
    Ok(Some(rows))
}

fn ids_map(bytes: &[u8]) -> BTreeMap<i64, String> {
    let doc = ids::decode(bytes, ids::Profile::Animation);
    doc.entries
        .iter()
        .map(|entry| (entry.value as i64, doc.name(entry).to_owned()))
        .collect()
}

/// Union all declared ids. A present INI wins even if its drawing family is unknown.
#[must_use]
pub fn build_index(
    codes: &[u8],
    names: &[u8],
    declarations: &[(&str, Option<&[u8]>)],
    table: Option<&Table>,
) -> Vec<AnimationSet> {
    let codes = ids_map(codes);
    let names = ids_map(names);
    let mut ids: BTreeSet<i64> = codes.keys().chain(names.keys()).copied().collect();
    let mut inis = BTreeMap::new();
    for &(name, bytes) in declarations {
        if !name.is_empty()
            && name.len() <= 4
            && name.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(id) = i64::from_str_radix(name, 16)
        {
            ids.insert(id);
            // Resource names are normalized to four hexadecimal digits by the index resolver.
            if name.len() == 4
                && let Some(bytes) = bytes
            {
                inis.insert(id, animation_ini::read(bytes));
            }
        }
    }
    ids.into_iter()
        .map(|id| {
            let ini = inis.get(&id);
            let row = if ini.is_none() {
                table.and_then(|t| t.iter().find(|(key, _)| *key == id).map(|(_, row)| row))
            } else {
                None
            };
            let section = ini
                .and_then(animation_ini::AnimationIni::family)
                .or_else(|| row.map(|r| r.section.as_str()));
            let layout = if let Some(ini) = ini {
                layout_of(ini.section.as_deref(), ini.split_bams)
            } else {
                layout_of(section, row.and_then(|r| r.split_bams))
            };
            let prefixes = if let Some(ini) = ini {
                let mut prefixes = Vec::new();
                if let Some(prefix) = &ini.resref {
                    // Installed armour counts are tiny; bounded output prevents damaged declarations from
                    // expanding a small source into an unbounded transport allocation.
                    let levels = ini.armor_max.unwrap_or(1).clamp(0, 65535);
                    for level in 1..=levels {
                        let letter = if level == levels {
                            &ini.armor_specific
                        } else {
                            &ini.armor_base
                        };
                        prefixes.push((
                            level,
                            letter.as_ref().map_or_else(
                                || prefix.clone(),
                                |letter| format!("{}{letter}", prefix.chars().take(3).collect::<String>()),
                            ),
                        ));
                    }
                }
                prefixes
            } else {
                row.map(|r| {
                    r.prefixes
                        .iter()
                        .enumerate()
                        .map(|(i, prefix)| ((i + 1) as i64, prefix.clone()))
                        .collect()
                })
                .unwrap_or_default()
            };
            let base = if let Some(ini) = ini {
                ini.resref
                    .as_ref()
                    .zip(ini.armor_base.as_ref())
                    .map(|(p, b)| format!("{}{b}", p.chars().take(3).collect::<String>()))
            } else {
                row.and_then(|r| r.base.clone())
            };
            let overlays = ini
                .map(|i| i.weapon_overlays.as_slice())
                .or_else(|| row.and_then(|r| r.overlays.as_deref()))
                .unwrap_or_default();
            let resref = ini
                .and_then(|i| i.resref.as_deref())
                .or_else(|| row.and_then(|r| r.prefixes.first().map(String::as_str)));
            let layers = layer_prefixes(section, resref, overlays);
            let scheme = if matches!(section, Some("character" | "character_old")) {
                Scheme::Character
            } else if layout.is_some() {
                Scheme::Layout
            } else {
                Scheme::Unimplemented {
                    reason: if ini.is_none() && row.is_none() {
                        "no INI declares this animation and no table covers it".into()
                    } else {
                        format!("the {} scheme is not implemented yet", section.unwrap_or("unnamed"))
                    },
                }
            };
            AnimationSet {
                id,
                code: codes.get(&id).cloned().unwrap_or_default(),
                name: names.get(&id).cloned().unwrap_or_default(),
                prefix_by_armour: prefixes,
                base_prefix: base,
                paperdoll_prefix: ini
                    .and_then(|i| i.resref_paperdoll.clone())
                    .or_else(|| row.and_then(|r| r.paperdoll.clone())),
                scheme,
                section: section.map(str::to_owned),
                layout,
                band_stride: declared_stride(section),
                layer_prefixes: if layers.is_empty() { None } else { Some(layers) },
                coarse_bands: coarse_bands(section, ini.and_then(|i| i.path_smooth)).then_some(true),
                new_palette: ini.and_then(|i| i.new_palette.clone()),
            }
        })
        .collect()
}
