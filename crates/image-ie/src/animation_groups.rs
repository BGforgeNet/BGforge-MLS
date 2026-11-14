//! Declared block layouts and names. Unknown combinations remain unnamed.

use crate::animation_actions;
use image_core::{
    Error,
    animation_set::{ActionId, ActionScheme},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<ActionId>,
    /// Legacy declarations use either one detail string or a per-code string map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unused: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockSequence {
    pub code: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<ActionId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reversed: Option<bool>,
}

type Table = BTreeMap<String, Vec<Group>>;
static TABLE: OnceLock<Result<Table, String>> = OnceLock::new();
fn table() -> Result<&'static Table, Error> {
    TABLE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../spec/animation-groups.json")).map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| Error::Invalid(format!("Invalid animation block table: {error}")))
}

fn lookup<'a>(table: &'a Table, token: &str, scheme: &str, count: usize, section: Option<&str>) -> Option<&'a [Group]> {
    let structural = format!("{token}/{scheme}/{count}");
    section
        .and_then(|section| table.get(&format!("{section}/{structural}")))
        .or_else(|| table.get(&structural))
        .map(Vec::as_slice)
}
pub fn groups(
    names: &[&str],
    count: usize,
    scheme: Option<&str>,
    section: Option<&str>,
) -> Result<Option<&'static [Group]>, Error> {
    let Some(scheme) = scheme else { return Ok(None) };
    let table = table()?;
    for name in names {
        let lower = name.to_lowercase();
        let stem = lower.rsplit_once('.').map_or(lower.as_str(), |(stem, _)| stem);
        for candidate in [stem, stem.strip_suffix('e').unwrap_or(stem)] {
            for token in ["g1", "g2", "g3", "g4", "g5", "ca", "a1", "a2", "a3", "a4", "a5", "a6"] {
                if candidate
                    .rfind(token)
                    .is_some_and(|at| candidate[at + token.len()..].bytes().all(|b| b.is_ascii_digit()))
                    && let Some(found) = lookup(table, token, scheme, count, section)
                {
                    return Ok(Some(found));
                }
            }
        }
        if section.is_some()
            && let Some(found) = lookup(table, "-", scheme, count, section)
        {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn sequence_name(code: &str) -> &str {
    match code {
        "WK" => "walk",
        "SC" => "combat ready",
        "SD" => "stand",
        "GH" => "get hit",
        "DE" => "die",
        "TW" => "twitch",
        "SL" => "sleep",
        "GU" => "get up",
        "A1" | "A2" | "A3" | "A4" | "A5" => "attack",
        "CA" => "cast spell",
        "SP" => "conjure spell",
        "EMERGE" => "emerge",
        "HIDE" => "hide",
        _ => code,
    }
}
fn detail<'a>(group: &'a Group, code: &str) -> Option<&'a str> {
    let value = group.detail.as_ref()?;
    value.as_str().or_else(|| {
        value
            .as_object()
            .and_then(|fields| fields.get(code))
            .and_then(Value::as_str)
    })
}
fn qualified(base: &str, ordinal: Option<u32>, detail: Option<&str>) -> String {
    let numbered = ordinal.map_or_else(|| base.into(), |n| format!("{base} {n}"));
    detail.map_or_else(|| numbered.clone(), |detail| format!("{numbered} ({detail})"))
}
#[must_use]
pub fn sequences(group: &Group) -> Vec<BlockSequence> {
    let Some(codes) = &group.codes else { return Vec::new() };
    codes
        .iter()
        .map(|code| {
            let id = if codes.len() == 1 {
                group.id
            } else {
                let id = animation_actions::decode(ActionScheme::ActionCodes, code).id;
                (id != ActionId::Unpinned).then_some(id)
            };
            let detail = detail(group, code);
            let words = qualified(sequence_name(code), group.ordinal, detail);
            let mut chars = words.chars();
            let name = chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            });
            BlockSequence {
                code: code.clone(),
                name,
                id,
                detail: detail.map(str::to_owned),
                reversed: (code == "GU" && codes.iter().any(|c| matches!(c.as_str(), "DE" | "SL" | "TW")))
                    .then_some(true),
            }
        })
        .collect()
}
#[must_use]
pub fn label(group: &Group) -> String {
    let Some(codes) = &group.codes else {
        return "(unused)".into();
    };
    let whole = group.detail.as_ref().and_then(Value::as_str);
    let names: Vec<_> = codes
        .iter()
        .map(|code| {
            qualified(
                sequence_name(code),
                None,
                if whole.is_some() { None } else { detail(group, code) },
            )
        })
        .collect();
    let joined = if names.len() <= 1 {
        names.first().cloned().unwrap_or_default()
    } else {
        format!("{} or {}", names[..names.len() - 1].join(", "), names[names.len() - 1])
    };
    format!("{} - {}", codes.join("/"), qualified(&joined, group.ordinal, whole))
}
