//! Byte-span transport for declarations. Engine interpretation stays in image-ie.

use formats_ie::store::Failure;
use image_core::{
    animation_set::{ActionEntry, ActionRef, ActionScheme, decode_action, encode_action},
    set_manifest,
};
use image_ie::{animation_actions, animation_index, animation_ini, animation_members};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
enum Operation {
    IniRead,
    IniWrite {
        declaration: animation_ini::Declaration,
    },
    Table {
        flavour: String,
    },
    Members {
        available: Vec<String>,
    },
    SetManifest,
    ActionDecode {
        scheme: ActionScheme,
        code: String,
    },
    ActionEncode {
        target: ActionScheme,
        action: ActionRef,
    },
    Index {
        resources: Vec<Resource>,
        table: Option<Vec<(i64, animation_index::TableAnimation)>>,
    },
}

fn action_entries(scheme: ActionScheme) -> &'static [ActionEntry] {
    match scheme {
        ActionScheme::Character => animation_actions::CHARACTER,
        ActionScheme::ActionCodes => animation_actions::ACTION_CODES,
        ActionScheme::CycleNumbers => &[],
        ActionScheme::FalloutCritter => image_fallout::animation::CRITTER_ACTIONS,
    }
}

#[derive(Debug, Serialize)]
struct ArmourMembers {
    armour: i64,
    members: Vec<animation_members::Member>,
}
#[derive(Debug, Serialize)]
struct SetMembers {
    id: i64,
    armours: Vec<ArmourMembers>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    resref: String,
    extension: String,
    start: usize,
    length: usize,
    readable: Option<bool>,
}

pub(super) fn call(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let operation: Operation = super::parse(options, "animation options")?;
    match operation {
        Operation::ActionDecode { scheme, code } => super::json(&decode_action(action_entries(scheme), scheme, &code)),
        Operation::ActionEncode { target, action } => {
            super::json(&encode_action(action_entries(target), target, &action))
        }
        Operation::SetManifest => {
            let value = super::parse(bytes, "set manifest")?;
            let manifest = set_manifest::read(&value).map_err(|error| Failure::BadInput(error.to_string()))?;
            super::json(&manifest)
        }
        Operation::Members { available } => {
            let sets: Vec<animation_index::AnimationSet> = super::parse(bytes, "animation sets")?;
            let available: BTreeSet<_> = available.into_iter().collect();
            let exists = |name: &str| available.contains(name);
            let rows: Vec<_> = sets
                .iter()
                .map(|set| {
                    let levels: BTreeSet<_> = set.prefix_by_armour.iter().map(|(armour, _)| *armour).collect();
                    SetMembers {
                        id: set.id,
                        armours: levels
                            .into_iter()
                            .map(|armour| ArmourMembers {
                                armour,
                                members: animation_members::set_members(set, armour, &exists),
                            })
                            .collect(),
                    }
                })
                .collect();
            super::json(&rows)
        }
        Operation::IniRead => super::json(&animation_ini::read(bytes)),
        Operation::IniWrite { declaration } => super::json(&declaration.write()),
        Operation::Table { flavour } => super::json(
            &animation_index::table_for_flavour(&flavour)
                .map_err(|error| Failure::BadInput(format!("Invalid animation table: {error}")))?,
        ),
        Operation::Index { resources, table } => {
            let mut codes = &[][..];
            let mut names = &[][..];
            let mut declarations = Vec::new();
            for resource in &resources {
                let end = resource
                    .start
                    .checked_add(resource.length)
                    .ok_or_else(|| Failure::BadInput("Animation resource range overflow".into()))?;
                let data = bytes
                    .get(resource.start..end)
                    .ok_or_else(|| Failure::BadInput("Animation resource range outside input".into()))?;
                match resource.extension.as_str() {
                    "ids" if resource.resref.eq_ignore_ascii_case("ANISND") => codes = data,
                    "ids" if resource.resref.eq_ignore_ascii_case("ANIMATE") => names = data,
                    "ini" => declarations.push((
                        resource.resref.as_str(),
                        (resource.readable != Some(false)).then_some(data),
                    )),
                    _ => return Err(Failure::BadInput("Unknown animation resource".into())),
                }
            }
            let table = table.map(|rows| rows.into_iter().collect());
            super::json(&animation_index::build_index(
                codes,
                names,
                &declarations,
                table.as_ref(),
            ))
        }
    }
}
