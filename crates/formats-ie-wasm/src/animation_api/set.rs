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
