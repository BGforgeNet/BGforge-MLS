//! Declared members and file pairs. Existence is supplied by the resource host.

use crate::{
    animation_actions::{self, character_own_band},
    animation_index::{AnimationSet, Layout, Scheme},
};
use image_core::animation_set::{ActionRef, ActionScheme};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Member {
    pub label: String,
    pub name: String,
    pub action: ActionRef,
    pub resref: String,
    pub parts: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlays: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_band: Option<usize>,
}

fn cycle(label: &str, parts: Vec<String>) -> Member {
    Member {
        label: label.into(),
        name: label.into(),
        action: animation_actions::decode(ActionScheme::CycleNumbers, label),
        resref: String::new(),
        parts,
        layer: None,
        overlays: None,
        own_band: None,
    }
}
fn east(name: String) -> Vec<String> {
    vec![name.clone(), format!("{name}E")]
}
fn quarters(prefix: &str, group: &str, band: &str) -> Vec<String> {
    let base: Vec<String> = (1..=4).map(|q| format!("{prefix}{group}{q}{band}")).collect();
    let mut parts = base.clone();
    parts.extend(base.iter().map(|name| format!("{name}E")));
    parts
}
fn split(label: &str, parts: Vec<String>) -> Member {
    let mut member = cycle(label, parts);
    member.own_band = match label {
        "G11" => Some(0),
        "G1" => Some(1),
        "G12" => Some(2),
        "G13" => Some(3),
        "G14" => Some(4),
        "G15" => Some(5),
        "G2" => Some(0),
        "G21" => Some(1),
        "G22" => Some(2),
        "G23" => Some(3),
        "G24" => Some(4),
        "G25" => Some(5),
        "G26" => Some(6),
        _ => None,
    };
    member
}
const ACTION_LABELS: &[(&str, Option<&str>)] = &[
    ("A1", Some("attack")),
    ("A2", Some("jab")),
    ("A3", None),
    ("A4", Some("shoot")),
    ("CA", None),
    ("DE", Some("die")),
    ("GH", Some("get hit")),
    ("GU", Some("get up")),
    ("SC", Some("combat stance")),
    ("SD", Some("stand")),
    ("SL", Some("sleep")),
    ("SP", None),
    ("TW", Some("twitch")),
    ("WK", Some("walk")),
];

fn candidates(layout: Layout, prefix: &str, exists: &dyn Fn(&str) -> bool) -> Vec<Member> {
    const GROUPS: [&str; 3] = ["G1", "G2", "G3"];
    match layout {
        Layout::Bare => {
            let mut member = cycle(prefix, vec![prefix.into()]);
            member.action.code.clear();
            vec![member]
        }
        Layout::Cycles => GROUPS.iter().map(|g| cycle(g, east(format!("{prefix}{g}")))).collect(),
        Layout::Quadrant => GROUPS.iter().map(|g| cycle(g, quarters(prefix, g, ""))).collect(),
        Layout::SplitCycles => GROUPS
            .iter()
            .flat_map(|g| {
                let mut members = vec![split(g, east(format!("{prefix}{g}")))];
                members.extend((1..=6).map(|band| split(&format!("{g}{band}"), east(format!("{prefix}{g}{band}")))));
                members
            })
            .collect(),
        Layout::Pieces => (1..=5)
            .map(|stance| {
                let parts = (0..=2)
                    .flat_map(|tens| {
                        (0..=8).flat_map(move |ones| {
                            (1..=9).map(move |tile| format!("{prefix}{stance}{tile}{tens}{ones}"))
                        })
                    })
                    .collect();
                cycle(&format!("G{stance}"), parts)
            })
            .collect(),
        Layout::Actions => ACTION_LABELS
            .iter()
            .map(|&(code, gloss)| {
                let mut member = cycle(code, east(format!("{prefix}{code}")));
                member.action = animation_actions::decode(ActionScheme::ActionCodes, code);
                if let Some(gloss) = gloss {
                    member.label = format!("{code} - {gloss}");
                    let mut chars = gloss.chars();
                    member.name = chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().collect::<String>() + chars.as_str()
                    });
                }
                member
            })
            .collect(),
        Layout::ActionsOrCycles => {
            let actions = candidates(Layout::Actions, prefix, exists);
            if actions
                .iter()
                .any(|member| member.parts.iter().any(|part| exists(part)))
            {
                actions
            } else {
                let mut members = candidates(Layout::Cycles, prefix, exists);
                members.extend(actions);
                members
            }
        }
        Layout::Mixed => {
            let is_split = GROUPS
                .iter()
                .any(|g| (1..=6).any(|band| (1..=4).any(|q| exists(&format!("{prefix}{g}{q}{band}")))));
            let mut members: Vec<Member> = GROUPS
                .iter()
                .flat_map(|g| {
                    if is_split {
                        let mut members = vec![split(g, quarters(prefix, g, ""))];
                        members.extend(
                            (1..=6).map(|band| split(&format!("{g}{band}"), quarters(prefix, g, &band.to_string()))),
                        );
                        members
                    } else {
                        vec![cycle(g, quarters(prefix, g, ""))]
                    }
                })
                .collect();
            members.extend(candidates(Layout::Pieces, prefix, exists));
            members.extend(candidates(Layout::Cycles, prefix, exists));
            members.extend(candidates(Layout::Actions, prefix, exists));
            members
        }
        Layout::Character | Layout::CharacterOld => Vec::new(),
    }
}

#[must_use]
pub fn scheme_members(
    layout: Layout,
    prefix: Option<&str>,
    exists: &dyn Fn(&str) -> bool,
    layer: Option<&str>,
) -> Vec<Member> {
    let Some(prefix) = prefix else { return Vec::new() };
    candidates(layout, prefix, exists)
        .into_iter()
        .filter_map(|mut member| {
            member.parts.retain(|part| exists(part));
            member.resref = member.parts.first()?.clone();
            if let Some(layer) = layer {
                member.label = format!("{} ({layer})", member.label);
                member.name = format!("{} ({layer})", member.name);
                member.layer = Some(layer.into());
            }
            Some(member)
        })
        .collect()
}

fn character_member(set: &AnimationSet, armour: i64, code: &str, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    let own = &set.prefix_by_armour.iter().find(|(level, _)| *level == armour)?.1;
    if code == "INV" {
        return set.paperdoll_prefix.as_ref().map(|p| format!("{p}{armour}{code}"));
    }
    let name = format!("{own}{armour}{code}");
    if exists(&name) {
        return Some(name);
    }
    if let Some(base) = &set.base_prefix {
        let base = format!("{base}{armour}{code}");
        if exists(&base) {
            return Some(base);
        }
    }
    Some(name)
}

/// The standing file for characters, otherwise the first resolved layout member.
#[must_use]
pub fn preview(set: &AnimationSet, armour: i64, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    if matches!(set.scheme, Scheme::Character) {
        return character_member(set, armour, "G1", exists);
    }
    scheme_members(
        set.layout?,
        set.prefix_by_armour
            .iter()
            .find(|(level, _)| *level == armour)
            .map(|(_, name)| name.as_str()),
        exists,
        None,
    )
    .first()
    .map(|member| member.resref.clone())
}

#[must_use]
pub fn set_members(set: &AnimationSet, armour: i64, exists: &dyn Fn(&str) -> bool) -> Vec<Member> {
    if matches!(set.scheme, Scheme::Character) {
        let mut codes = vec!["G1".to_owned()];
        codes.extend((1..=9).map(|i| format!("A{i}")));
        codes.extend(["CA", "SA", "SS", "SX"].map(str::to_owned));
        codes.extend((11..=19).map(|i| format!("G{i}")));
        codes.push("INV".into());
        let resolved: Vec<_> = codes
            .iter()
            .filter_map(|code| {
                character_member(set, armour, code, exists)
                    .filter(|name| exists(name))
                    .map(|name| (code, name))
            })
            .collect();
        let is_split = resolved.iter().filter(|(code, _)| code.starts_with('G')).count() > 1;
        return resolved
            .into_iter()
            .map(|(code, name)| {
                let label = animation_actions::character_label(code);
                let companion = format!("{name}E");
                let mut parts = vec![name.clone()];
                if exists(&companion) {
                    parts.push(companion);
                }
                Member {
                    label: label.clone(),
                    name: label,
                    action: animation_actions::decode(ActionScheme::Character, code),
                    resref: name,
                    parts,
                    layer: None,
                    overlays: None,
                    own_band: if is_split { character_own_band(code) } else { None },
                }
            })
            .collect();
    }
    let Some(layout) = set.layout else { return Vec::new() };
    let prefix = set
        .prefix_by_armour
        .iter()
        .find(|(level, _)| *level == armour)
        .map(|(_, prefix)| prefix.as_str());
    let mut members = scheme_members(layout, prefix, exists, None);
    let base: Vec<_> = members
        .iter()
        .map(|m| (m.action.code.clone(), m.resref.clone()))
        .collect();
    let label = match set.section.as_deref() {
        Some("monster_layered_spell") => Some("weapon overlay"),
        Some("monster_ankheg") => Some("second piece"),
        _ => None,
    };
    for prefix in set.layer_prefixes.iter().flatten() {
        let layer = scheme_members(layout, Some(prefix), exists, label);
        members.extend(layer.into_iter().map(|mut member| {
            member.overlays = base
                .iter()
                .rev()
                .find(|(code, _)| *code == member.action.code)
                .map(|(_, name)| name.clone());
            member
        }));
    }
    members
}
