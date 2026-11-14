//! Packed neutral models at the host boundary. Pixels never enter JSON.
use formats_ie::store::Failure;
use image_core::{
    animation_set::{Action, ActionScheme, Identity, Set, Variant},
    interchange,
    packet::{self, PacketFrame},
    set_conversion::{self, BandLayout, Naming, Target},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct TargetInput {
    label: String,
    stored: Vec<image_core::animation_set::Facing>,
    shown: Vec<image_core::animation_set::Facing>,
    files: String,
    stride: Option<usize>,
    pair_east: Option<bool>,
    base_slots: Option<usize>,
    fixed_palette: bool,
    weapons_in_art: bool,
    declaration: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NamingInput {
    scheme: ActionScheme,
    prefix: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    identity: Identity,
    variants: Vec<VariantInput>,
    files: Vec<FileInput>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VariantInput {
    armour: Option<i64>,
    files: Vec<String>,
    actions: Vec<Action>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInput {
    resref: String,
    key: String,
    model: crate::image_api::Encode,
    source: Option<String>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputFile {
    resref: String,
    source_resref: String,
    directional: bool,
    key: String,
    sequences: Vec<Vec<usize>>,
    model: image_core::ColourModel,
}
#[derive(Debug, Serialize)]
struct Output {
    outcome: &'static str,
    files: Vec<OutputFile>,
    losses: Vec<OutputLoss>,
}
#[derive(Debug, Serialize)]
struct OutputLoss {
    kind: &'static str,
    detail: String,
}
fn invalid(message: impl Into<String>) -> Failure {
    Failure::BadInput(message.into())
}
fn get<'a>(files: &'a BTreeMap<String, Vec<u8>>, name: &str) -> Result<&'a [u8], Failure> {
    files
        .get(name)
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(format!("Missing set artifact {name}")))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReadFile {
    resref: String,
    key: String,
    source_key: String,
    sequences: Vec<Vec<usize>>,
    transparent: u8,
    compressed: bool,
    direction_layout: String,
    rle: Vec<bool>,
    model: image_core::ColourModel,
    pages: Vec<(u32, String)>,
    source_blocks: Option<Vec<Vec<image_ie::bam_v2::Block>>>,
}
#[derive(Debug, Serialize)]
struct ReadVariant {
    armour: Option<i64>,
    files: Vec<String>,
    actions: Vec<Action>,
}
#[derive(Debug, Serialize)]
struct Inventory {
    armour: i64,
    resref: String,
    error: Option<String>,
}
#[derive(Debug, Serialize)]
struct Picture {
    armour: Option<i64>,
    key: String,
}
#[derive(Debug, Serialize)]
struct ReadOutput {
    identity: Identity,
    variants: Vec<ReadVariant>,
    files: Vec<ReadFile>,
    inventory: Vec<Inventory>,
    pictures: Vec<Picture>,
}

fn pack_model(animation: &image_core::Animation) -> Result<Vec<u8>, Failure> {
    let records = animation
        .frames
        .iter()
        .enumerate()
        .map(|(index, frame)| {
            Ok(PacketFrame {
                index: u32::try_from(index).map_err(|_| invalid("Frame index too large"))?,
                model: animation.model,
                ..PacketFrame::from(frame)
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    packet::pack(&records, animation.palette.as_ref(), 1, 0).map_err(|error| invalid(error.to_string()))
}

pub(super) fn compose_member(bytes: &[u8]) -> Result<Vec<u8>, Failure> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ComposeInput {
        files: Vec<FileInput>,
        transparent: u8,
    }
    let packet = interchange::unpack_files(bytes).map_err(|error| invalid(error.to_string()))?;
    let mut input: ComposeInput = super::super::parse(get(&packet, "set.json")?, "member models")?;
    let models = input
        .files
        .iter_mut()
        .map(|file| crate::image_api::model_payload(get(&packet, &file.key)?, &mut file.model))
        .collect::<Result<Vec<_>, Failure>>()?;
    let refs: Vec<_> = models.iter().collect();
    let result =
        image_core::set_composition::compose(&refs, input.transparent).map_err(|error| invalid(error.to_string()))?;
    let Some(model) = result else {
        return Ok(b"null".to_vec());
    };
    let output = BTreeMap::from([
        ("pixels".into(), pack_model(&model)?),
        (
            "result.json".into(),
            super::super::json(&serde_json::json!({ "model": model.model, "sequences": model.sequences }))?,
        ),
    ]);
    interchange::pack_files(&output).map_err(|error| invalid(error.to_string()))
}

pub(super) fn read(bytes: &[u8], flavour: &str) -> Result<Vec<u8>, Failure> {
    let mut resources = interchange::unpack_files(bytes).map_err(|error| invalid(error.to_string()))?;
    let declaration: image_ie::animation_index::AnimationSet =
        super::super::parse(get(&resources, "declaration.json")?, "set declaration")?;
    resources.remove("declaration.json");
    let result =
        image_ie::animation_set::read(&declaration, flavour, &resources).map_err(|error| invalid(error.to_string()))?;
    let mut output = BTreeMap::new();
    let mut files = Vec::new();
    let mut models = BTreeMap::new();
    for variant in &result.set.variants {
        for (resref, document) in &variant.files {
            if models.contains_key(resref) {
                continue;
            }
            let model = document.animation().map_err(|error| invalid(error.to_string()))?;
            let key = format!("{}.pixels", files.len());
            let source_key = format!("{}.source", files.len());
            output.insert(key.clone(), pack_model(&model)?);
            output.insert(source_key.clone(), document.unchanged_bytes().to_vec());
            let sequences = model.sequences.clone();
            let part = image_ie::animation_directions::PartTables {
                frame_count: model.frames.len(),
                frame_areas: Vec::new(),
                sequences: sequences
                    .iter()
                    .map(|refs| {
                        Ok(image_ie::animation_directions::Sequence {
                            frame_refs: refs
                                .iter()
                                .map(|&index| i64::try_from(index).map_err(|_| invalid("Sequence index too large")))
                                .collect::<Result<_, _>>()?,
                            facing: image_core::animation_set::Facing::None,
                        })
                    })
                    .collect::<Result<_, Failure>>()?,
            };
            let direction_layout = image_ie::animation_directions::interpret(&part.sequences, part.frame_count)
                .filter(|analysis| analysis.detected)
                .map_or("non-directional", |analysis| analysis.scheme)
                .into();
            files.push(ReadFile {
                resref: resref.clone(),
                key,
                source_key,
                sequences,
                transparent: document.transparent(),
                compressed: document.compressed(),
                direction_layout,
                rle: document.rle(),
                model: model.model,
                pages: document
                    .pages()
                    .map(|pages| {
                        pages
                            .iter()
                            .map(|(&page, bytes)| {
                                let key = format!("MOS{page:04}.PVRZ");
                                output.insert(key.clone(), bytes.clone());
                                (page, key)
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                source_blocks: document.source_blocks(),
            });
            models.insert(resref.clone(), model);
        }
    }
    let mut pictures = Vec::new();
    for (index, variant) in result.set.variants.iter().enumerate() {
        let Some(action) = variant.actions.first() else {
            continue;
        };
        let parts: Vec<_> = action.resrefs.iter().filter_map(|name| models.get(name)).collect();
        let Some(first) = parts.first() else {
            continue;
        };
        let transparent = variant
            .files
            .iter()
            .find(|(name, _)| action.resrefs.first() == Some(name))
            .map_or(0, |(_, document)| document.transparent());
        let composed = if parts.len() == 1 {
            None
        } else {
            image_core::set_composition::compose(&parts, transparent).map_err(|error| invalid(error.to_string()))?
        };
        let picture = composed.as_ref().unwrap_or(first);
        let cycles: Vec<_> = match &action.cycles {
            image_core::animation_set::Cycles::Directional { directions } => {
                directions.iter().map(|direction| direction.sequence_index).collect()
            }
            image_core::animation_set::Cycles::Ordered { sequence_indices } => sequence_indices.clone(),
        };
        let frames = cycles
            .iter()
            .filter_map(|&cycle| {
                picture
                    .sequences
                    .get(cycle)?
                    .iter()
                    .find_map(|&index| picture.frames.get(index).cloned())
            })
            .collect();
        let key = format!("picture-{index}.pixels");
        output.insert(
            key.clone(),
            pack_model(&image_core::Animation {
                frames,
                sequences: Vec::new(),
                ..picture.clone()
            })?,
        );
        pictures.push(Picture {
            armour: variant.armour,
            key,
        });
    }
    let header = ReadOutput {
        identity: result.set.identity,
        variants: result
            .set
            .variants
            .into_iter()
            .map(|variant| ReadVariant {
                armour: variant.armour,
                files: variant.files.into_iter().map(|(name, _)| name).collect(),
                actions: variant.actions,
            })
            .collect(),
        files,
        inventory: result
            .inventory
            .into_iter()
            .map(|member| Inventory {
                armour: member.armour,
                resref: member.resref,
                error: member.error.map(|error| error.to_string()),
            })
            .collect(),
        pictures,
    };
    output.insert("result.json".into(), super::super::json(&header)?);
    interchange::pack_files(&output).map_err(|error| invalid(error.to_string()))
}

pub(super) fn convert(bytes: &[u8], target: TargetInput, naming: NamingInput) -> Result<Vec<u8>, Failure> {
    let packet = interchange::unpack_files(bytes).map_err(|e| invalid(e.to_string()))?;
    let input: Input = super::super::parse(get(&packet, "set.json")?, "neutral set")?;
    let mut documents = BTreeMap::new();
    for mut file in input.files {
        let model = crate::image_api::model_payload(get(&packet, &file.key)?, &mut file.model)?;
        if documents.insert(file.resref, Rc::new(model)).is_some() {
            return Err(invalid("Duplicate neutral member"));
        }
    }
    let variants = input
        .variants
        .into_iter()
        .map(|variant| {
            Ok(Variant {
                armour: variant.armour,
                actions: variant.actions,
                files: variant
                    .files
                    .into_iter()
                    .map(|name| {
                        let document = documents
                            .get(&name)
                            .ok_or_else(|| invalid(format!("Missing neutral member {name}")))?;
                        Ok((name, Rc::clone(document)))
                    })
                    .collect::<Result<_, Failure>>()?,
            })
        })
        .collect::<Result<_, Failure>>()?;
    let set = Set {
        identity: input.identity,
        variants,
    };
    let slots = if target.files == "frm-rotations" {
        target.stored.clone()
    } else {
        image_ie::animation_directions::facings(target.stride.unwrap_or(0), false)
    };
    let profile = Target {
        label: target.label,
        stored: target.stored,
        shown: target.shown,
        slots,
        rotations: target.files == "frm-rotations",
        fixed_palette: target.fixed_palette,
        weapons_in_art: target.weapons_in_art,
    };
    let entries = super::action_entries(naming.scheme);
    let layouts = if naming.scheme == ActionScheme::Character {
        entries
            .iter()
            .map(|entry| {
                let (bands, at) = image_ie::animation_actions::character_file_layout(entry.code);
                (entry.code.into(), BandLayout { bands, at })
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    let rules = Naming {
        scheme: naming.scheme,
        entries,
        prefix: &naming.prefix,
        armour: matches!(naming.scheme, ActionScheme::Character | ActionScheme::FalloutCritter),
        one_file_per_action: naming.scheme != ActionScheme::CycleNumbers,
        layouts,
    };
    let result = match set_conversion::convert(&set, &profile, &rules, 0) {
        Ok(result) => result,
        Err(error) => {
            return super::super::json(&serde_json::json!({"outcome": "refused", "reason": error.to_string()}));
        }
    };
    let outcome = if result.lossless() { "lossless" } else { "lossy" };
    let mut packed = BTreeMap::new();
    let mut files = Vec::new();
    for (index, file) in result.files.into_iter().enumerate() {
        let records = file
            .animation
            .frames
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                Ok(PacketFrame {
                    index: u32::try_from(index).map_err(|_| invalid("Frame index too large"))?,
                    model: file.animation.model,
                    ..PacketFrame::from(frame)
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        let key = format!("{index}.pixels");
        packed.insert(
            key.clone(),
            packet::pack(&records, file.animation.palette.as_ref(), 1, 0).map_err(|e| invalid(e.to_string()))?,
        );
        files.push(OutputFile {
            resref: file.resref,
            source_resref: file.source_resref,
            directional: file.directional,
            key,
            sequences: file.animation.sequences,
            model: file.animation.model,
        });
    }
    let output = Output {
        outcome,
        files,
        losses: result
            .losses
            .into_iter()
            .map(|loss| OutputLoss {
                kind: loss.kind,
                detail: loss.detail,
            })
            .collect(),
    };
    packed.insert("result.json".into(), super::super::json(&output)?);
    // Target pairing and container serialization follow the shared model rebuild at the engine boundary.
    let _ = (target.pair_east, target.base_slots, target.declaration);
    interchange::pack_files(&packed).map_err(|e| invalid(e.to_string()))
}

pub(super) fn write(bytes: &[u8], pages: BTreeMap<String, u32>) -> Result<Vec<u8>, Failure> {
    let packet = interchange::unpack_files(bytes).map_err(|error| invalid(error.to_string()))?;
    let input: Input = super::super::parse(get(&packet, "set.json")?, "neutral set")?;
    let mut documents = BTreeMap::new();
    let mut edits = BTreeMap::new();
    for mut file in input.files {
        let source = file
            .source
            .ok_or_else(|| invalid("Neutral member has no source artifact"))?;
        let document = image_ie::animation_document::MemberDocument::open(get(&packet, &source)?.to_vec(), &packet)
            .map_err(|error| invalid(error.to_string()))?;
        let model = crate::image_api::model_payload(get(&packet, &file.key)?, &mut file.model)?;
        edits.insert(file.resref.clone(), model);
        documents.insert(file.resref, Rc::new(document));
    }
    let variants = input
        .variants
        .into_iter()
        .map(|variant| {
            Ok(Variant {
                armour: variant.armour,
                actions: variant.actions,
                files: variant
                    .files
                    .into_iter()
                    .map(|name| {
                        let document = documents
                            .get(&name)
                            .ok_or_else(|| invalid(format!("Missing neutral member {name}")))?;
                        Ok((name, Rc::clone(document)))
                    })
                    .collect::<Result<_, Failure>>()?,
            })
        })
        .collect::<Result<_, Failure>>()?;
    let set = Set {
        identity: input.identity,
        variants,
    };
    let options = pages
        .into_iter()
        .map(|(name, base_page)| {
            (
                name,
                image_ie::bam_v2::WriteOptions {
                    base_page: Some(base_page),
                    ..image_ie::bam_v2::WriteOptions::default()
                },
            )
        })
        .collect();
    let written = image_ie::animation_set::write_with_options(&set, &edits, &options)
        .map_err(|error| invalid(error.to_string()))?;
    let files = written
        .into_iter()
        .map(|file| (format!("{}.{}", file.resref, file.extension), file.bytes))
        .collect();
    interchange::pack_files(&files).map_err(|error| invalid(error.to_string()))
}
