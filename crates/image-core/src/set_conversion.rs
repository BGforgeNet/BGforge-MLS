//! Direction placement for set conversion, independent of file naming and resource lookup.

use crate::animation_set::{ActionEncoding, ActionEntry, ActionScheme, DetailFate, Set, encode_action};
use crate::{
    Animation, Error, Frame,
    animation_set::{Action, Cycles, Facing},
};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandLayout {
    pub bands: usize,
    pub at: usize,
}
impl Default for BandLayout {
    fn default() -> Self {
        Self { bands: 1, at: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming<'a> {
    pub scheme: ActionScheme,
    pub entries: &'a [ActionEntry],
    pub prefix: &'a str,
    pub armour: bool,
    pub one_file_per_action: bool,
    pub layouts: BTreeMap<String, BandLayout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    pub kind: &'static str,
    pub detail: String,
    pub lossy: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedFile {
    pub resref: String,
    pub source_resref: String,
    pub animation: Animation,
    pub directional: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub files: Vec<ConvertedFile>,
    pub losses: Vec<Loss>,
}
impl Conversion {
    fn note(&mut self, kind: &'static str, detail: String, lossy: bool) {
        if !self
            .losses
            .iter()
            .any(|loss| loss.kind == kind && loss.detail == detail)
        {
            self.losses.push(Loss { kind, detail, lossy });
        }
    }
    #[must_use]
    pub fn lossless(&self) -> bool {
        self.losses.iter().all(|loss| !loss.lossy)
    }
}

fn same_animation(one: &Action, other: &Action) -> bool {
    one.band == other.band && one.reversed == other.reversed && one.resrefs == other.resrefs
}
fn candidates(naming: &Naming<'_>, action: &Action) -> Vec<ActionEncoding> {
    encode_action(naming.entries, naming.scheme, &action.action)
}
fn layout(naming: &Naming<'_>, code: &str) -> BandLayout {
    naming.layouts.get(code).copied().unwrap_or_default()
}
fn seats_rotations(action: &Action) -> bool {
    match &action.cycles {
        Cycles::Directional { .. } => true,
        Cycles::Ordered { sequence_indices } => sequence_indices.len() == 1,
    }
}
fn seat(mut animation: Animation, layout: BandLayout, stride: usize) -> Result<Animation, Error> {
    if layout.bands == 0 || layout.at >= layout.bands {
        return Err(Error::Invalid("Invalid target band skeleton".into()));
    }
    let count = layout.bands.checked_mul(stride).ok_or(Error::TooLarge)?;
    if layout.bands == 1 || animation.sequences.len() == count {
        return Ok(animation);
    }
    if animation.sequences.len() != stride {
        return Err(Error::Invalid("Member does not fit target band skeleton".into()));
    }
    let at = layout.at.checked_mul(stride).ok_or(Error::TooLarge)?;
    let sequences = std::mem::replace(&mut animation.sequences, vec![Vec::new(); count]);
    animation.sequences[at..at + stride].clone_from_slice(&sequences);
    Ok(animation)
}

struct Job<'a> {
    source: Rc<Animation>,
    actions: Vec<Action>,
    action: &'a Action,
    armour: Option<i64>,
    resref: &'a str,
    code: String,
}
fn member(job: &Job<'_>, code: &str, target: &Target, naming: &Naming<'_>) -> Result<ConvertedFile, Error> {
    let animation = seat(
        rebuild(&job.source, &job.actions, target)?,
        layout(naming, code),
        target.slots.len(),
    )
    .map_err(|_| {
        Error::Invalid(format!(
            "{} ({}) is not the one direction band the target's {code} file seats.",
            job.action.label, job.resref
        ))
    })?;
    let level = if naming.armour {
        job.armour.map(|level| level.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    Ok(ConvertedFile {
        resref: format!("{}{level}{code}", naming.prefix),
        source_resref: job.resref.into(),
        animation,
        directional: job
            .actions
            .iter()
            .any(|action| matches!(action.cycles, Cycles::Directional { .. })),
    })
}

/// Plan, assemble, assign target names and rebuild a whole set. A refusal returns no artifact bundle.
pub fn convert(
    set: &Set<Animation>,
    target: &Target,
    naming: &Naming<'_>,
    transparent: u8,
) -> Result<Conversion, Error> {
    if target.slots.is_empty() {
        return Err(Error::Invalid(format!(
            "This does not know how {} lays its files out.",
            target.label
        )));
    }
    if set.variants.len() > 1 && !naming.armour {
        return Err(Error::Invalid("Target names cannot distinguish armour levels".into()));
    }
    let mut out = Conversion {
        files: Vec::new(),
        losses: Vec::new(),
    };
    let mut unmapped = Vec::new();
    let mut undirectional = Vec::new();
    let mut unassemblable = Vec::new();
    for variant in &set.variants {
        check_directions(&variant.actions, target)?;
        for action in &variant.actions {
            if let Cycles::Directional { directions } = &action.cycles {
                let absent: Vec<_> = directions
                    .iter()
                    .filter(|d| !target.shown.contains(&d.facing))
                    .map(|d| d.facing)
                    .collect();
                if !absent.is_empty() {
                    out.note(
                        "directions-unrepresentable",
                        format!("the target has no slot for {absent:?}"),
                        false,
                    );
                }
                let dropped: Vec<_> = directions
                    .iter()
                    .filter(|d| target.shown.contains(&d.facing) && !target.stored.contains(&d.facing))
                    .map(|d| d.facing)
                    .collect();
                if !dropped.is_empty() {
                    out.note(
                        "drawn-facings-mirrored",
                        format!("{dropped:?} are drawn and the target mirrors them: {}", action.label),
                        true,
                    );
                }
            }
        }
        let mut originals = Vec::<&Action>::new();
        let mut wanted = Vec::<String>::new();
        for action in &variant.actions {
            if originals.iter().any(|other| same_animation(action, other)) {
                continue;
            }
            originals.push(action);
            wanted.extend(candidates(naming, action).into_iter().map(|candidate| candidate.code));
        }
        let mut groups = Vec::<(&str, Vec<&Action>)>::new();
        for action in &variant.actions {
            if let Some(resref) = action.resrefs.first() {
                if let Some((_, actions)) = groups.iter_mut().find(|(name, _)| *name == resref) {
                    actions.push(action);
                } else {
                    groups.push((resref, vec![action]));
                }
            }
        }
        let mut taken = BTreeMap::<String, &Action>::new();
        let mut jobs = Vec::new();
        for (resref, packed) in groups {
            let first = packed[0];
            let parts: Vec<_> = first
                .resrefs
                .iter()
                .filter_map(|name| {
                    variant
                        .files
                        .iter()
                        .find(|(file, _)| file == name)
                        .map(|(_, document)| document.as_ref())
                })
                .collect();
            let source = if parts.len() != first.resrefs.len() {
                None
            } else if parts.len() == 1 {
                Some(parts[0].clone())
            } else {
                crate::set_composition::compose(&parts, transparent)?
            };
            let Some(source) = source else {
                unassemblable.push(resref);
                out.note(
                    "parts-unassemblable",
                    format!("{resref} is drawn from files this cannot assemble into one picture, so it is left out"),
                    true,
                );
                continue;
            };
            let source = Rc::new(source);
            if parts.len() > 1 {
                out.note(
                    "parts-composed",
                    format!("{} are assembled into one file", first.resrefs.join(" + ")),
                    false,
                );
            }
            let whole = candidates(naming, first)
                .into_iter()
                .find(|candidate| !taken.contains_key(&candidate.code));
            let fills = whole
                .as_ref()
                .is_some_and(|candidate| layout(naming, &candidate.code).bands == packed.len());
            let units = if naming.one_file_per_action && !fills {
                packed.into_iter().map(|action| vec![action]).collect()
            } else {
                vec![packed]
            };
            for actions in units {
                let action = actions[0];
                let shared = taken.values().find(|other| same_animation(action, other));
                let named = candidates(naming, action)
                    .into_iter()
                    .find(|candidate| !taken.contains_key(&candidate.code));
                if let Some(shared) = shared
                    && named.as_ref().is_none_or(|candidate| wanted.contains(&candidate.code))
                {
                    out.note(
                        "action-shares-target-file",
                        format!(
                            "{} is drawn from the same frames as {}, so it shares that file",
                            action.label, shared.label
                        ),
                        false,
                    );
                    continue;
                }
                let Some(named) = named else {
                    unmapped.push(action);
                    out.note(
                        "action-unmapped",
                        format!("{} has no counterpart in the target", action.label),
                        true,
                    );
                    continue;
                };
                if target.rotations && !actions.iter().any(|action| seats_rotations(action)) {
                    undirectional.push(action);
                    out.note(
                        "directions-undeclared",
                        format!(
                            "{} has no declared facings, so nothing can seat the target's rotations",
                            action.label
                        ),
                        true,
                    );
                    continue;
                }
                taken.insert(named.code.clone(), action);
                if named.detail != DetailFate::Kept {
                    out.note(
                        "action-code-detail",
                        format!(
                            "{} becomes {}, which {}",
                            action.label,
                            named.code,
                            if named.detail == DetailFate::Assumed {
                                "names a weapon or grip the source did not"
                            } else {
                                "carries no grip or weapon of its own"
                            }
                        ),
                        false,
                    );
                }
                let job = Job {
                    source: Rc::clone(&source),
                    actions: actions.into_iter().cloned().collect(),
                    action,
                    armour: variant.armour,
                    resref,
                    code: named.code,
                };
                out.files.push(member(&job, &job.code, target, naming)?);
                jobs.push(job);
            }
        }
        for job in jobs {
            for candidate in candidates(naming, job.action) {
                if taken.contains_key(&candidate.code) {
                    continue;
                }
                taken.insert(candidate.code.clone(), job.action);
                out.files.push(member(&job, &candidate.code, target, naming)?);
                out.note(
                    "action-name-filled",
                    format!(
                        "{} is another of the target's names for {}, and is written from the same frames",
                        candidate.code, job.action.label
                    ),
                    false,
                );
            }
        }
    }
    if out.files.is_empty() {
        let labels = |actions: &[&Action]| {
            actions
                .iter()
                .map(|action| action.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let reason = if !undirectional.is_empty() {
            format!(
                "This set's facings are inferred rather than declared, so none of its members can fill the target's rotations: {}.",
                labels(&undirectional)
            )
        } else if !unassemblable.is_empty() {
            format!(
                "Every member of this set is drawn from files this cannot assemble: {}.",
                unassemblable.join(", ")
            )
        } else if unmapped.is_empty() {
            "This set has no member to convert.".into()
        } else if unmapped
            .iter()
            .all(|action| action.action.id == crate::animation_set::ActionId::Unpinned)
        {
            format!(
                "Nothing states what this set's actions depict, so the target can name none of them: {}.",
                labels(&unmapped)
            )
        } else {
            format!(
                "The target has no counterpart for any of this set's actions: {}.",
                labels(&unmapped)
            )
        };
        return Err(Error::Invalid(reason));
    }
    if target.fixed_palette {
        out.note(
            "palette-remapped-to-default",
            "the target holds its own palette and remaps what it is given".into(),
            false,
        );
    }
    if target.weapons_in_art {
        out.note(
            "weapon-layer-unrepresentable",
            "the target draws a weapon into the art itself, so the result is unarmed".into(),
            false,
        );
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub label: String,
    pub stored: Vec<Facing>,
    pub shown: Vec<Facing>,
    pub slots: Vec<Facing>,
    pub rotations: bool,
    pub fixed_palette: bool,
    pub weapons_in_art: bool,
}

#[must_use]
pub const fn mirror(facing: Facing) -> Facing {
    match facing {
        Facing::Ne => Facing::Nw,
        Facing::E => Facing::W,
        Facing::Se => Facing::Sw,
        Facing::Sw => Facing::Se,
        Facing::W => Facing::E,
        Facing::Nw => Facing::Ne,
        Facing::Nne => Facing::Nnw,
        Facing::Ene => Facing::Wnw,
        Facing::Ese => Facing::Wsw,
        Facing::Sse => Facing::Ssw,
        Facing::Ssw => Facing::Sse,
        Facing::Wsw => Facing::Ese,
        Facing::Wnw => Facing::Ene,
        Facing::Nnw => Facing::Nne,
        Facing::N | Facing::S | Facing::None => facing,
    }
}

fn mirror_frame(frame: &Frame, model: crate::ColourModel) -> Result<Frame, Error> {
    frame.validate(model)?;
    let width = usize::try_from(frame.width).map_err(|_| Error::TooLarge)?;
    let height = usize::try_from(frame.height).map_err(|_| Error::TooLarge)?;
    let stride = model.stride();
    let mut pixels = vec![0; frame.pixels.len()];
    for row in 0..height {
        for col in 0..width {
            let from = (row * width + col) * stride;
            let to = (row * width + width - 1 - col) * stride;
            pixels[to..to + stride].copy_from_slice(&frame.pixels[from..from + stride]);
        }
    }
    let x = i64::from(frame.width) - 1 - i64::from(frame.offset_x);
    Ok(Frame {
        width: frame.width,
        height: frame.height,
        pixels,
        offset_x: i32::try_from(x).map_err(|_| Error::TooLarge)?,
        offset_y: frame.offset_y,
    })
}

/// Check direction coverage before rebuilding any member. Missing art cannot fill a finer target.
pub fn check_directions(actions: &[Action], target: &Target) -> Result<(), Error> {
    if target.slots.is_empty() {
        return Err(Error::Invalid("Target has no file layout".into()));
    }
    for action in actions {
        if let Cycles::Directional { directions } = &action.cycles {
            let missing: Vec<_> = target
                .stored
                .iter()
                .filter(|&&facing| {
                    !directions
                        .iter()
                        .any(|direction| direction.facing == facing || direction.facing == mirror(facing))
                })
                .collect();
            if !missing.is_empty() {
                let missing = missing
                    .iter()
                    .map(|facing| format!("{facing:?}").to_ascii_uppercase())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(Error::Invalid(format!(
                    "{}: no art for target facings [{missing}]",
                    action.label
                )));
            }
        }
    }
    Ok(())
}

/// Rebuild all bands on one shared frame pool. Only mirrors add frames; ordered cycles keep their order.
pub fn rebuild(source: &Animation, actions: &[Action], target: &Target) -> Result<Animation, Error> {
    check_directions(actions, target)?;
    let limit = crate::MAX_ANIMATION_PIXELS * source.model.stride();
    let mut pixels = source.frames.iter().try_fold(0_usize, |total, frame| {
        total
            .checked_add(frame.pixels.len())
            .filter(|&n| n <= limit)
            .ok_or(Error::TooLarge)
    })?;
    let mut out = Animation {
        sequences: Vec::new(),
        ..source.clone()
    };
    for action in actions {
        let played = |mut sequence: Vec<usize>| {
            if action.reversed == Some(true) {
                sequence.reverse();
            }
            sequence
        };
        match &action.cycles {
            Cycles::Ordered { sequence_indices } => {
                let sequences: Vec<_> = sequence_indices
                    .iter()
                    .filter_map(|&index| source.sequences.get(index).cloned())
                    .map(played)
                    .collect();
                if target.rotations && sequences.len() == 1 {
                    out.sequences.extend(vec![sequences[0].clone(); target.slots.len()]);
                } else {
                    out.sequences.extend(sequences);
                }
            }
            Cycles::Directional { directions } => {
                let mut mirrored = BTreeMap::new();
                for slot in &target.slots {
                    if !target.stored.contains(slot) {
                        out.sequences.push(Vec::new());
                        continue;
                    }
                    let own = directions.iter().rev().find(|direction| direction.facing == *slot);
                    let direction = own.or_else(|| {
                        directions
                            .iter()
                            .rev()
                            .find(|direction| direction.facing == mirror(*slot))
                    });
                    let mut sequence = direction
                        .and_then(|d| source.sequences.get(d.sequence_index))
                        .cloned()
                        .unwrap_or_default();
                    if own.is_none() {
                        for index in &mut sequence {
                            // Invalid references are sentinels, not frames that can be mirrored.
                            if let Some(frame) = source.frames.get(*index) {
                                if let Some(&mapped) = mirrored.get(index) {
                                    *index = mapped;
                                } else {
                                    let mapped = out.frames.len();
                                    let frame = mirror_frame(frame, source.model)?;
                                    pixels = pixels
                                        .checked_add(frame.pixels.len())
                                        .filter(|&n| n <= limit)
                                        .ok_or(Error::TooLarge)?;
                                    out.frames.push(frame);
                                    mirrored.insert(*index, mapped);
                                    *index = mapped;
                                }
                            }
                        }
                    }
                    out.sequences.push(played(sequence));
                }
            }
        }
    }
    Ok(out)
}
