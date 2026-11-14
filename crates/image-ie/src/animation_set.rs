//! Source-owned set documents. Resource lookup and output paths belong to the host.

use crate::{
    animation_bands,
    animation_directions::{PartTables, Sequence},
    animation_index::AnimationSet,
    animation_members,
    bam::Bam,
};
use image_core::{
    Animation, Error,
    animation_set::{Action, ActionId, Cycles, Direction, Facing, Identity, Set, Variant},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberStatus {
    pub armour: i64,
    pub resref: String,
    pub error: Option<Error>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResult {
    pub set: Set<Bam>,
    pub inventory: Vec<MemberStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub resref: String,
    pub bytes: Vec<u8>,
}

/// Read each resource once, including files shared by armour variants or actions.
pub fn read(
    declaration: &AnimationSet,
    flavour: &str,
    resources: &BTreeMap<String, Vec<u8>>,
) -> Result<ReadResult, Error> {
    let exists = |name: &str| resources.contains_key(name);
    let mut documents = BTreeMap::<String, Result<Rc<Bam>, Error>>::new();
    let mut inventory = Vec::new();
    let mut variants = Vec::new();
    let levels: BTreeSet<_> = declaration.prefix_by_armour.iter().map(|(armour, _)| armour).collect();
    for armour in levels {
        let members = animation_members::set_members(declaration, *armour, &exists);
        let mut names = BTreeSet::new();
        let mut files = Vec::new();
        let mut tables = BTreeMap::new();
        for name in members.iter().flat_map(|member| &member.parts) {
            if !names.insert(name.clone()) {
                continue;
            }
            let document = documents.entry(name.clone()).or_insert_with(|| {
                let bytes = resources
                    .get(name)
                    .ok_or_else(|| Error::Invalid("Missing member resource".into()))?;
                let document = Bam::open(bytes.clone())?;
                // An unreadable frame is a lost member, while header diagnostics remain on its document.
                document.animation()?;
                Ok(Rc::new(document))
            });
            inventory.push(MemberStatus {
                armour: *armour,
                resref: name.clone(),
                error: document.as_ref().err().cloned(),
            });
            if let Ok(document) = document {
                tables.insert(
                    name.clone(),
                    PartTables {
                        sequences: document
                            .sequences
                            .iter()
                            .map(|refs| {
                                Ok(Sequence {
                                    frame_refs: refs
                                        .iter()
                                        .map(|&index| i64::try_from(index).map_err(|_| Error::TooLarge))
                                        .collect::<Result<_, _>>()?,
                                    facing: Facing::None,
                                })
                            })
                            .collect::<Result<_, Error>>()?,
                        frame_count: document.frames.len(),
                        frame_areas: document
                            .frames
                            .iter()
                            .map(|frame| image_core::pixel_count(frame.width, frame.height))
                            .collect::<Result<_, _>>()?,
                    },
                );
                files.push((name.clone(), Rc::clone(document)));
            }
        }
        let mut actions = Vec::new();
        for stance in animation_bands::stances(declaration, *armour, &exists, &tables)? {
            let resrefs: Vec<_> = stance
                .parts
                .into_iter()
                .filter(|name| tables.contains_key(name))
                .collect();
            if resrefs.is_empty() {
                continue;
            }
            let cycles = if stance.confidence == "declared" {
                Cycles::Directional {
                    directions: stance
                        .slots
                        .into_iter()
                        .map(|slot| Direction {
                            facing: slot.facing,
                            sequence_index: slot.seq_index,
                        })
                        .collect(),
                }
            } else {
                Cycles::Ordered {
                    sequence_indices: stance.slots.into_iter().map(|slot| slot.seq_index).collect(),
                }
            };
            actions.push(Action {
                label: stance.label,
                action: stance.action,
                resrefs,
                band: stance.band,
                reversed: stance.reversed,
                cycles,
            });
        }
        for member in members
            .into_iter()
            .filter(|member| member.action.id == ActionId::Paperdoll)
        {
            if let Some(table) = tables.get(&member.resref) {
                actions.push(Action {
                    label: member.label,
                    action: member.action,
                    resrefs: vec![member.resref],
                    band: 0,
                    reversed: None,
                    cycles: Cycles::Ordered {
                        sequence_indices: (0..table.sequences.len()).collect(),
                    },
                });
            }
        }
        if !actions.is_empty() {
            let mut retained = BTreeSet::new();
            let files = actions
                .iter()
                .flat_map(|action| &action.resrefs)
                .filter(|name| retained.insert((*name).clone()))
                .filter_map(|name| files.iter().find(|(file, _)| file == name).cloned())
                .collect();
            variants.push(Variant {
                armour: Some(*armour),
                files,
                actions,
            });
        }
    }
    Ok(ReadResult {
        set: Set {
            identity: Identity {
                source_id: declaration.id,
                code: declaration.code.clone(),
                name: declaration.name.clone(),
                source_flavour: flavour.into(),
                source_section: declaration.section.clone(),
            },
            variants,
        },
        inventory,
    })
}

/// Return a complete bundle before the host writes anything. Unedited files retain their exact container bytes.
pub fn write(set: &Set<Bam>, edits: &BTreeMap<String, Animation>) -> Result<Vec<Artifact>, Error> {
    let mut seen = BTreeSet::new();
    let mut artifacts = Vec::new();
    for (name, document) in set.variants.iter().flat_map(|variant| &variant.files) {
        if !seen.insert(name) {
            continue;
        }
        let bytes = match edits.get(name) {
            Some(animation) => document.write(animation)?,
            None => document.unchanged_bytes().to_vec(),
        };
        artifacts.push(Artifact {
            resref: name.clone(),
            bytes,
        });
    }
    Ok(artifacts)
}
