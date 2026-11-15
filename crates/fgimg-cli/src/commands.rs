use crate::{
    HELP, Result,
    asset::{self, Asset},
    files,
};
use image_core::{
    animation_set::{Action, ActionId, ActionRef, ActionScheme, Cycles, Direction, Facing, Identity, Set, Variant},
    interchange::Meta,
    set_conversion::{self, Naming, Target},
    set_manifest,
};
use image_fallout::frm;
use image_ie::{animation_index, animation_members, bam_v2::BamV2, pair};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, rc::Rc};

pub(crate) fn run(args: &[&str]) -> Result<(Value, bool)> {
    let value = match args {
        ["bench", samples, inputs @ ..] => crate::bench::run(samples, inputs)?,
        ["probe", root, flavour, query, tokens @ ..] => crate::probe::run(Path::new(root), flavour, query, tokens)?,
        ["inspect", "--game", root] => {
            let root = Path::new(root);
            let entries = std::fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
            let (family, resources) = if entries
                .iter()
                .any(|entry| entry.file_name().to_string_lossy().eq_ignore_ascii_case("chitin.key"))
            {
                let session = session_ie::Session::open(root)?;
                (
                    "ie",
                    session
                        .list("bam")?
                        .into_iter()
                        .map(|name| format!("{name}.BAM"))
                        .collect::<Vec<_>>(),
                )
            } else {
                let game = crate::fallout::FalloutGame::open(root)?;
                (
                    "fallout",
                    game.list()
                        .into_iter()
                        .filter(|name| crate::fallout::is_frame(name))
                        .collect(),
                )
            };
            json!({"format":"game","family":family,"resources":resources,"diagnostics":[]})
        }
        [command @ ("inspect" | "validate"), name, "--game", root] => {
            let source = Asset::from_game(Path::new(root), name)?;
            let valid = *command != "validate" || source.diagnostics.is_empty();
            return Ok((source.info(), valid));
        }
        ["export", name, directory, "--game", root] => {
            let source = Asset::from_game(Path::new(root), name)?;
            let artifacts = source.export()?;
            files::save(Path::new(directory), &artifacts)?;
            json!({"directory":directory,"files":artifacts.keys().collect::<Vec<_>>()})
        }
        [command @ ("inspect" | "validate"), input] => {
            let info = asset::inspect(Path::new(input))?;
            let valid = *command != "validate" || info["diagnostics"].as_array().is_some_and(Vec::is_empty);
            return Ok((info, valid));
        }
        ["export", input, directory] => {
            let source = Asset::open(Path::new(input))?;
            let artifacts = source.export()?;
            files::save(Path::new(directory), &artifacts)?;
            json!({"directory": directory, "files": artifacts.keys().collect::<Vec<_>>()})
        }
        ["import", directory, format, output] => import(Path::new(directory), format, Path::new(output))?,
        ["convert", input, format, output] => convert(Path::new(input), format, Path::new(output))?,
        ["split", "frm", input, output] => {
            let source = Asset::open(Path::new(input))?;
            json!({"files": asset::encode(&source, "fr0-fr5", Path::new(output))?})
        }
        ["split", "bam", input, base, east] => {
            let source = Asset::open(Path::new(input))?;
            let (a, b) = pair::split(&source.animation, pair::Blocks::default())?;
            let mut written = Vec::new();
            for (a, path) in [(a, base), (b, east)] {
                let part = Asset {
                    animation: a,
                    meta: source.meta.clone(),
                    diagnostics: Vec::new(),
                    facings: Vec::new(),
                };
                written.extend(asset::encode(&part, "bam", Path::new(path))?);
            }
            json!({"files": written})
        }
        ["compose", "frm", output, p0, p1, p2, p3, p4, p5] => {
            let parts = [p0, p1, p2, p3, p4, p5].map(|p| {
                if *p == "-" {
                    Ok(None)
                } else {
                    Asset::open(Path::new(p)).map(|s| Some(s.animation))
                }
            });
            let mut models = std::array::from_fn(|_| None);
            for (i, p) in parts.into_iter().enumerate() {
                models[i] = p?;
            }
            let source = Asset {
                animation: frm::combine(&models)?,
                meta: Meta::default(),
                diagnostics: Vec::new(),
                facings: Vec::new(),
            };
            json!({"files": asset::encode(&source, "frm", Path::new(output))?})
        }
        ["compose", "bam", output, base, east] => {
            let a = Asset::open(Path::new(base))?;
            let b = Asset::open(Path::new(east))?;
            let source = Asset {
                animation: pair::combine(
                    &a.animation,
                    &b.animation,
                    a.meta.transparent_index.unwrap_or(0),
                    b.meta.transparent_index.unwrap_or(0),
                )?,
                ..a
            };
            json!({"files": asset::encode(&source, "bam", Path::new(output))?})
        }
        ["export-set", game, flavour, id, output] => export_set(Path::new(game), flavour, id, Path::new(output))?,
        _ => return Err(format!("usage:\n{HELP}").into()),
    };
    Ok((value, true))
}

fn import(directory: &Path, format: &str, output: &Path) -> Result<Value> {
    if !matches!(format, "frm" | "fr0-fr5" | "bam" | "bamc" | "bamv2") {
        return Err(format!("unknown target format: {format}").into());
    }
    if directory.join("set.json").exists() {
        let manifest = set_manifest::read(&serde_json::from_slice(&files::read(&directory.join("set.json"))?)?)?;
        let mut prepared = BTreeMap::<String, Asset>::new();
        for member in manifest.members {
            files::safe(&member.directory)?;
            files::safe(&member.resref)?;
            let asset = Asset::open(&directory.join(&member.directory))?;
            let ext = if matches!(format, "bam" | "bamc" | "bamv2") {
                "bam"
            } else {
                "frm"
            };
            let name = if format == "fr0-fr5" {
                member.resref
            } else {
                format!("{}.{}", member.resref, ext)
            };
            if let Some(previous) = prepared.get(&name) {
                if previous.animation != asset.animation || previous.meta != asset.meta {
                    return Err(format!("conflicting set members: {name}").into());
                }
            } else {
                prepared.insert(name, asset);
            }
        }
        std::fs::create_dir(output)?;
        let mut written = Vec::new();
        let mut base_page = 0_u32;
        for (name, asset) in prepared {
            let artifacts = asset::encode_at(&asset, format, &output.join(name), base_page)?;
            let pages = artifacts.iter().filter(|p| p.ends_with(".PVRZ")).count();
            base_page = base_page
                .checked_add(u32::try_from(pages)?)
                .ok_or("texture page allocation overflow")?;
            written.extend(artifacts);
        }
        return Ok(json!({"files": written}));
    }
    let source = Asset::open(directory)?;
    if format == "bamv2" && output.exists() {
        let (files, lossy) = asset::import_onto(&source, output)?;
        return Ok(json!({"files": files, "losses": if lossy { vec!["BC3 texture compression"] } else { vec![] }}));
    }
    Ok(
        json!({"files": asset::encode(&source, format, output)?, "losses": if format == "bamv2" { vec!["BC3 texture compression"] } else { vec![] }}),
    )
}

fn convert(input: &Path, format: &str, output: &Path) -> Result<Value> {
    if !matches!(format, "frm" | "bam" | "bamc" | "bamv2") {
        return Err(format!("unknown target format: {format}").into());
    }
    let mut source = Asset::open(input)?;
    let directions = if source.meta.source_format == "frm" {
        Some(vec![
            Facing::Ne,
            Facing::E,
            Facing::Se,
            Facing::Sw,
            Facing::W,
            Facing::Nw,
        ])
    } else if source.meta.direction_layout.as_deref() == Some("ie8") && source.animation.sequences.len() == 8 {
        Some(image_ie::animation_directions::IE8.to_vec())
    } else {
        None
    };
    let cycles = match directions {
        Some(facings) => Cycles::Directional {
            directions: facings
                .into_iter()
                .enumerate()
                .map(|(sequence_index, facing)| Direction { facing, sequence_index })
                .collect(),
        },
        None => Cycles::Ordered {
            sequence_indices: (0..source.animation.sequences.len()).collect(),
        },
    };
    if format == "frm" && matches!(&cycles, Cycles::Ordered { sequence_indices } if sequence_indices.len() != 1) {
        return Err("FRM conversion requires declared directions or one non-directional cycle".into());
    }
    let action = Action {
        label: "animation".into(),
        action: ActionRef {
            scheme: ActionScheme::ActionCodes,
            id: ActionId::Unpinned,
            code: "AN".into(),
            detail: None,
        },
        resrefs: vec!["INPUT".into()],
        band: 0,
        reversed: None,
        cycles,
    };
    let set = Set {
        identity: Identity {
            source_id: 0,
            code: String::new(),
            name: String::new(),
            source_flavour: String::new(),
            source_section: None,
        },
        variants: vec![Variant {
            armour: None,
            files: vec![("INPUT".into(), Rc::new(source.animation.clone()))],
            actions: vec![action],
        }],
    };
    let facings = if format == "frm" {
        vec![Facing::Ne, Facing::E, Facing::Se, Facing::Sw, Facing::W, Facing::Nw]
    } else {
        image_ie::animation_directions::IE8.to_vec()
    };
    let target = Target {
        label: format.into(),
        stored: facings.clone(),
        shown: facings.clone(),
        slots: facings,
        rotations: format == "frm",
        fixed_palette: false,
        weapons_in_art: false,
    };
    let naming = Naming {
        scheme: ActionScheme::ActionCodes,
        entries: &[],
        prefix: "OUTPUT",
        armour: false,
        one_file_per_action: true,
        layouts: BTreeMap::new(),
    };
    let converted = set_conversion::convert(&set, &target, &naming, source.meta.transparent_index.unwrap_or(0))?;
    let animation = converted
        .files
        .into_iter()
        .next()
        .ok_or("conversion produced no file")?
        .animation;
    let losses = converted
        .losses
        .iter()
        .map(|l| json!({"kind":l.kind,"detail":l.detail,"lossy":l.lossy}))
        .collect::<Vec<_>>();
    source.animation = animation;
    let mut losses = losses;
    if format == "bamv2" {
        losses.push(json!({"kind":"texture-compression","detail":"BAM v2 uses lossy BC3 texture pages","lossy":true}));
    }
    if format == "frm" && source.animation.palette != Some(asset::fallout_palette()?) {
        return Err(
            "FRM conversion needs the Fallout palette; palette remapping is unavailable in the native core".into(),
        );
    }
    let written = asset::encode(&source, format, output)?;
    Ok(json!({"files":written,"lossless":losses.iter().all(|l| l["lossy"] == false),"losses":losses}))
}

fn export_set(game: &Path, flavour: &str, id: &str, output: &Path) -> Result<Value> {
    let session = session_ie::Session::open(game)?;
    let id = i64::from_str_radix(id.trim_start_matches("0x"), 16)?;
    let codes = if session.exists("ANISND", "ids")? {
        session.read("ANISND", "ids")?
    } else {
        Vec::new()
    };
    let names = if session.exists("ANIMATE", "ids")? {
        session.read("ANIMATE", "ids")?
    } else {
        Vec::new()
    };
    let mut declarations = Vec::new();
    for name in session.list("ini")? {
        declarations.push((name.clone(), session.read(&name, "ini")?));
    }
    let declarations = declarations
        .iter()
        .map(|(name, bytes)| (name.as_str(), Some(bytes.as_slice())))
        .collect::<Vec<_>>();
    let table = animation_index::table_for_flavour(flavour)?;
    let index = animation_index::build_index(&codes, &names, &declarations, table.as_ref());
    let declaration = index
        .iter()
        .find(|s| s.id == id)
        .ok_or("animation id is not declared")?;
    let mut resources = BTreeMap::new();
    for (armour, _) in &declaration.prefix_by_armour {
        let members = animation_members::set_members(declaration, *armour, &|name| {
            session.exists(name, "bam").unwrap_or(false)
        });
        for name in members.iter().flat_map(|m| &m.parts) {
            if resources.contains_key(name) {
                continue;
            }
            let bytes = session.read(name, "bam")?;
            if bytes.starts_with(b"BAM V2  ") {
                for page in BamV2::open(bytes.clone())?.required_pages(None) {
                    let name = format!("MOS{page:04}");
                    resources.insert(format!("{name}.PVRZ"), session.read(&name, "pvrz")?);
                }
            }
            resources.insert(name.clone(), bytes);
        }
    }
    let read = image_ie::animation_set::read(declaration, flavour, &resources)?;
    if let Some(status) = read.inventory.iter().find(|s| s.error.is_some()) {
        return Err(format!("{}: {:?}", status.resref, status.error).into());
    }
    let mut artifacts = BTreeMap::new();
    let mut members = Vec::new();
    for variant in read.set.variants {
        for (name, document) in variant.files {
            files::safe(&name)?;
            let armour = variant.armour.unwrap_or(1);
            let directory = name.clone();
            let source = Asset::from_bytes(document.unchanged_bytes().to_vec(), &resources)?;
            for (path, bytes) in source.export()? {
                let key = format!("{directory}/{path}");
                if let Some(previous) = artifacts.get(&key)
                    && previous != &bytes
                {
                    return Err(format!("conflicting set artifact: {key}").into());
                }
                artifacts.insert(key, bytes);
            }
            members.push(ExportMember {
                resref: name,
                armour,
                directory,
            });
        }
    }
    if members.is_empty() {
        return Err("animation set has no readable members".into());
    }
    let count = members.len();
    let manifest = ExportSet {
        manifest_version: 1,
        kind: "bgforge-animation-set",
        source: ExportSource {
            id,
            title: declaration.name.clone(),
            flavour: flavour.into(),
        },
        members,
    };
    set_manifest::read(&serde_json::to_value(&manifest)?)?;
    artifacts.insert("set.json".into(), serde_json::to_vec_pretty(&manifest)?);
    files::save(output, &artifacts)?;
    Ok(json!({"directory":output,"members":count,"files":artifacts.len()}))
}

// Game ids and armour levels are integers. Keep their JSON spelling identical to the directory writer.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportSet {
    manifest_version: u32,
    kind: &'static str,
    source: ExportSource,
    members: Vec<ExportMember>,
}
#[derive(serde::Serialize)]
struct ExportSource {
    id: i64,
    title: String,
    flavour: String,
}
#[derive(serde::Serialize)]
struct ExportMember {
    resref: String,
    armour: i64,
    directory: String,
}
