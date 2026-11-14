//! Installed animation metadata through native declaration and stance resolution.
use crate::Result;
use image_core::animation_set::Facing;
use image_ie::{
    animation_bands,
    animation_directions::{PartTables, Sequence},
    animation_index, animation_members,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) fn run(root: &Path, flavour: &str, query: &str, tokens: &[&str]) -> Result<Value> {
    let game = session_ie::Session::open(root)?;
    let available: BTreeSet<_> = game.list("bam")?.into_iter().map(|s| s.to_uppercase()).collect();
    let exists = |name: &str| available.contains(&name.to_uppercase());
    match query {
        "files" => {
            let prefix = tokens.first().copied().unwrap_or("").to_uppercase();
            return Ok(json!({"files":available.iter().filter(|n|n.starts_with(&prefix)).collect::<Vec<_>>()}));
        }
        "exists" => {
            return Ok(serde_json::to_value(
                tokens
                    .iter()
                    .map(|name| ((*name).to_owned(), exists(name)))
                    .collect::<BTreeMap<_, _>>(),
            )?);
        }
        "ini" => {
            let mut result = BTreeMap::new();
            for token in tokens {
                let id = i64::from_str_radix(token.trim_start_matches("0x"), 16)?;
                let name = format!("{id:04X}");
                let value = if game.exists(&name, "ini")? {
                    serde_json::to_value(image_ie::animation_ini::read(&game.read(&name, "ini")?))?
                } else {
                    Value::Null
                };
                result.insert(name, value);
            }
            return Ok(serde_json::to_value(result)?);
        }
        "set" | "members" | "cycles" => {}
        _ => return Err("unknown animation query".into()),
    }
    let read = |name: &str| -> Result<Vec<u8>> {
        if game.exists(name, "ids")? {
            Ok(game.read(name, "ids")?)
        } else {
            Ok(Vec::new())
        }
    };
    let mut declarations = Vec::new();
    for name in game.list("ini")? {
        declarations.push((name.clone(), game.read(&name, "ini")?));
    }
    let declarations = declarations
        .iter()
        .map(|(name, bytes)| (name.as_str(), Some(bytes.as_slice())))
        .collect::<Vec<_>>();
    let table = animation_index::table_for_flavour(flavour)?;
    let index = animation_index::build_index(&read("ANISND")?, &read("ANIMATE")?, &declarations, table.as_ref());
    let mut result = Vec::new();
    for token in tokens {
        let id = i64::from_str_radix(token.trim_start_matches("0x"), 16).ok();
        for set in index.iter().filter(|s| {
            id == Some(s.id)
                || s.code.to_uppercase().contains(&token.to_uppercase())
                || s.name.to_uppercase().contains(&token.to_uppercase())
        }) {
            let mut levels = Vec::new();
            for &(armour, _) in &set.prefix_by_armour {
                let members = animation_members::set_members(set, armour, &exists);
                if members.is_empty() {
                    continue;
                }
                let mut tables = BTreeMap::new();
                if query == "cycles" {
                    for name in members.iter().flat_map(|m| &m.parts) {
                        if tables.contains_key(name) || !exists(name) {
                            continue;
                        }
                        let bytes = game.read(name, "bam")?;
                        let parsed = if bytes.starts_with(b"BAM V2  ") {
                            image_ie::animation_document::read_v2_tables(bytes)
                        } else {
                            image_ie::bam::Bam::open(bytes).map(|bam| PartTables {
                                frame_count: bam.frames.len(),
                                frame_areas: bam
                                    .frames
                                    .iter()
                                    .map(|f| image_core::pixel_count(f.width, f.height).unwrap_or(0))
                                    .collect(),
                                sequences: bam
                                    .sequences
                                    .iter()
                                    .map(|refs| Sequence {
                                        frame_refs: refs.iter().filter_map(|&i| i64::try_from(i).ok()).collect(),
                                        facing: Facing::None,
                                    })
                                    .collect(),
                            })
                        };
                        if let Ok(table) = parsed {
                            tables.insert(name.clone(), table);
                        }
                    }
                }
                let stances = if query == "cycles" {
                    animation_bands::stances(set, armour, &exists, &tables)?
                } else {
                    Vec::new()
                };
                let merged = members
                    .iter()
                    .map(|member| {
                        let parts = member
                            .parts
                            .iter()
                            .filter_map(|name| tables.get(name).cloned())
                            .collect::<Vec<_>>();
                        json!({"member":member,"cycles":image_ie::animation_directions::merge_parts(&parts)})
                    })
                    .collect::<Vec<_>>();
                levels
                    .push(json!({"armour":armour,"members":members,"stances":stances,"tables":tables,"merged":merged}));
            }
            result.push(json!({"set":set,"levels":levels}));
        }
    }
    Ok(json!(result))
}
