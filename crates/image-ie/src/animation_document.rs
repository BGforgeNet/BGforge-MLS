//! A set member owns its source container and every referenced texture page.
use crate::{
    animation_directions::{PartTables, Sequence},
    bam::Bam,
    bam_v2::{self, BamV2, Block, WriteOptions},
    pvrz::Pvrz,
};
use image_core::{Animation, ColourModel, Error, animation_set::Facing};
use std::collections::BTreeMap;

/// Stance metadata without pixels, texture pages or texture block projections.
pub fn read_v2_tables(bytes: Vec<u8>) -> Result<PartTables, Error> {
    let source = BamV2::open(bytes)?;
    Ok(PartTables {
        frame_count: source.frames.len(),
        frame_areas: source
            .frames
            .iter()
            .map(|frame| usize::from(frame.width) * usize::from(frame.height))
            .collect(),
        sequences: source
            .cycles
            .iter()
            .map(|cycle| {
                let start = i64::from(cycle.frame_start);
                Sequence {
                    frame_refs: (start..start + i64::from(cycle.frame_count)).collect(),
                    facing: Facing::None,
                }
            })
            .collect(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberDocument {
    Indexed(Bam),
    Rgba {
        source: BamV2,
        pages: BTreeMap<u32, Vec<u8>>,
        model: Animation,
    },
}

impl MemberDocument {
    pub fn open(bytes: Vec<u8>, resources: &BTreeMap<String, Vec<u8>>) -> Result<Self, Error> {
        if !bytes.starts_with(b"BAM V2  ") {
            return Bam::open(bytes).map(Self::Indexed);
        }
        let mut source = BamV2::open(bytes)?;
        if let Some(issue) = source.diagnostics.iter().find(|issue| {
            matches!(
                issue.code,
                "truncated-header" | "frame-table" | "cycle-table" | "block-table"
            )
        }) {
            return Err(Error::Invalid(issue.message.clone()));
        }
        let mut pages = BTreeMap::new();
        let mut textures = BTreeMap::new();
        let mut area = 0_usize;
        for page in source.required_pages(None) {
            let name = format!("MOS{page:04}.PVRZ");
            let bytes = resources
                .get(&name)
                .ok_or_else(|| Error::Invalid(format!("Missing PVRZ page {name}")))?;
            let texture = Pvrz::open(bytes.clone())?.decode()?;
            area = area
                .checked_add(texture.rgba.len())
                .filter(|&n| n <= image_core::MAX_INFLATED_BYTES)
                .ok_or(Error::TooLarge)?;
            textures.insert(page, texture);
            pages.insert(page, bytes.clone());
        }
        let mut frames = Vec::new();
        let mut pixels = 0_usize;
        for index in 0..source.frames.len() {
            let frame = source.decode(index, &textures)?;
            pixels = pixels
                .checked_add(frame.pixels.len())
                .filter(|&n| n <= image_core::MAX_ANIMATION_PIXELS * 4)
                .ok_or(Error::TooLarge)?;
            frames.push(frame);
        }
        let sequences = source
            .cycles
            .iter()
            .map(|cycle| {
                let start = usize::from(cycle.frame_start);
                (start..start + usize::from(cycle.frame_count)).collect()
            })
            .collect();
        let model = Animation {
            model: ColourModel::Rgba,
            frames,
            sequences,
            fps: 15,
            ..Animation::default()
        };
        Ok(Self::Rgba { source, pages, model })
    }
    pub fn animation(&self) -> Result<Animation, Error> {
        match self {
            Self::Indexed(source) => source.animation(),
            Self::Rgba { model, .. } => Ok(model.clone()),
        }
    }
    #[must_use]
    pub fn unchanged_bytes(&self) -> &[u8] {
        match self {
            Self::Indexed(source) => source.unchanged_bytes(),
            Self::Rgba { source, .. } => source.bytes(),
        }
    }
    #[must_use]
    pub fn transparent(&self) -> u8 {
        match self {
            Self::Indexed(source) => source.transparent,
            Self::Rgba { .. } => 0,
        }
    }
    #[must_use]
    pub fn compressed(&self) -> bool {
        matches!(self, Self::Indexed(source) if source.compressed())
    }
    #[must_use]
    pub fn rle(&self) -> Vec<bool> {
        match self {
            Self::Indexed(source) => source.frames.iter().map(|frame| frame.rle).collect(),
            Self::Rgba { model, .. } => vec![false; model.frames.len()],
        }
    }
    #[must_use]
    pub fn pages(&self) -> Option<&BTreeMap<u32, Vec<u8>>> {
        match self {
            Self::Indexed(_) => None,
            Self::Rgba { pages, .. } => Some(pages),
        }
    }
    #[must_use]
    pub fn source_blocks(&self) -> Option<Vec<Vec<Block>>> {
        match self {
            Self::Indexed(_) => None,
            Self::Rgba { source, .. } => Some(
                source
                    .frames
                    .iter()
                    .map(|entry| source.frame_blocks(entry).to_vec())
                    .collect(),
            ),
        }
    }
    pub fn tables(&self) -> Result<PartTables, Error> {
        let (sequences, frame_count, frame_areas) = match self {
            Self::Indexed(source) => (
                source.sequences.clone(),
                source.frames.len(),
                source
                    .frames
                    .iter()
                    .map(|frame| image_core::pixel_count(frame.width, frame.height))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Rgba { model, .. } => (
                model.sequences.clone(),
                model.frames.len(),
                model
                    .frames
                    .iter()
                    .map(|frame| image_core::pixel_count(frame.width, frame.height))
                    .collect::<Result<_, _>>()?,
            ),
        };
        let sequences = sequences
            .into_iter()
            .map(|refs| {
                Ok(Sequence {
                    frame_refs: refs
                        .into_iter()
                        .map(|index| i64::try_from(index).map_err(|_| Error::TooLarge))
                        .collect::<Result<_, _>>()?,
                    facing: Facing::None,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(PartTables {
            sequences,
            frame_count,
            frame_areas,
        })
    }
    pub fn write(&self, edited: Option<&Animation>, options: Option<&WriteOptions>) -> Result<bam_v2::Output, Error> {
        match self {
            Self::Indexed(source) => Ok(bam_v2::Output {
                bam: match edited {
                    Some(model) => source.write(model)?,
                    None => source.unchanged_bytes().to_vec(),
                },
                pages: BTreeMap::new(),
            }),
            Self::Rgba { source, pages, model } => {
                let Some(edited) = edited.filter(|edited| *edited != model) else {
                    return Ok(bam_v2::Output {
                        bam: source.bytes().to_vec(),
                        pages: pages.clone(),
                    });
                };
                // Directory imports can expand repeated references into separate frames.
                // Match pixels and geometry independently of offsets and frame positions.
                // Equal pixels can occupy different atlas positions. Cycle positions
                // identify the original blocks when a directory reorders its frame pool.
                let mut preferred = vec![None; edited.frames.len()];
                for (incoming, original) in edited.sequences.iter().zip(&model.sequences) {
                    for (&index, &source_index) in incoming.iter().zip(original) {
                        if model.frames.get(source_index).is_some()
                            && let Some(slot) = preferred.get_mut(index)
                        {
                            slot.get_or_insert(source_index);
                        }
                    }
                }
                let matches = edited
                    .frames
                    .iter()
                    .enumerate()
                    .map(|(i, one)| {
                        let same = |other: &image_core::Frame| {
                            one.width == other.width && one.height == other.height && one.pixels == other.pixels
                        };
                        if let Some(index) = preferred[i].filter(|&index| same(&model.frames[index])) {
                            Some(index)
                        } else if model.frames.get(i).is_some_and(same) {
                            Some(i)
                        } else {
                            model.frames.iter().position(same)
                        }
                    })
                    .collect::<Vec<_>>();
                let mut options = options.cloned().unwrap_or_default();
                options.source_blocks = Some(
                    matches
                        .iter()
                        .map(|index| {
                            index.map_or_else(Vec::new, |index| source.frame_blocks(&source.frames[index]).to_vec())
                        })
                        .collect(),
                );
                options.retained_frames = Some(matches.iter().map(Option::is_some).collect());
                let encoded = bam_v2::encode(edited, options)?;
                if encoded.pages.keys().any(|page| pages.contains_key(page)) {
                    return Err(Error::Invalid("BAM v2 page allocation overlaps original pages".into()));
                }
                let mut retained = pages.clone();
                retained.extend(encoded.pages);
                Ok(bam_v2::Output {
                    bam: encoded.bam,
                    pages: retained,
                })
            }
        }
    }
}
