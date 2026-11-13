//! Frozen manifest v1 and filesystem-neutral PNG directory interchange.
use crate::{
    Animation, ColourModel, Error,
    png::{self, Png},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Meta {
    pub source_format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_frame: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent_index: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction_layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frm_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir_offsets_x: Option<Vec<i16>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir_offsets_y: Option<Vec<i16>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sequence {
    pub id: String,
    pub facing: String,
    pub offsets: Vec<[i32; 2]>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub manifest_version: u32,
    pub kind: String,
    pub meta: Meta,
    pub sequences: Vec<Sequence>,
}
fn invalid(s: &str) -> Error {
    Error::Invalid(s.into())
}
const FACINGS: [&str; 17] = [
    "NE", "E", "SE", "SW", "W", "NW", "N", "S", "NNE", "ENE", "ESE", "SSE", "SSW", "WSW", "WNW", "NNW", "none",
];
impl Manifest {
    pub fn validate(&self) -> Result<(), Error> {
        if self.manifest_version != 1 || self.kind != "bgforge-animation" {
            return Err(invalid("Unsupported animation manifest version or kind"));
        }
        if !["frm", "bam", "bamc", "bamv2"].contains(&self.meta.source_format.as_str()) {
            return Err(invalid("Invalid manifest sourceFormat"));
        }
        if self
            .meta
            .direction_layout
            .as_ref()
            .is_some_and(|s| !["frm6", "ie8", "ie9", "non-directional"].contains(&s.as_str()))
        {
            return Err(invalid("Invalid manifest directionLayout"));
        }
        for seq in &self.sequences {
            if !FACINGS.contains(&seq.facing.as_str()) {
                return Err(invalid("Invalid manifest facing"));
            }
        }
        Ok(())
    }
}
pub fn export_directory(anim: &Animation, meta: &Meta, facings: &[String]) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    anim.validate()?;
    if facings.len() != anim.sequences.len() {
        return Err(invalid("Every sequence requires a facing"));
    }
    let mut sequences = Vec::new();
    for (i, (refs, facing)) in anim.sequences.iter().zip(facings).enumerate() {
        let id = if facing == "none" {
            format!("{i:02}")
        } else {
            facing.clone()
        };
        let offsets = refs
            .iter()
            .map(|&r| [anim.frames[r].offset_x, anim.frames[r].offset_y])
            .collect();
        sequences.push(Sequence {
            id,
            facing: facing.clone(),
            offsets,
        });
    }
    let manifest = Manifest {
        manifest_version: 1,
        kind: "bgforge-animation".into(),
        meta: meta.clone(),
        sequences,
    };
    manifest.validate()?;
    let mut palette = anim.palette;
    if let Some(p) = &mut palette {
        for c in p.iter_mut() {
            c[3] = 255;
        }
        p[usize::from(meta.transparent_index.unwrap_or(0))][3] = 0;
    }
    let mut files = BTreeMap::new();
    files.insert(
        "manifest.json".into(),
        serde_json::to_vec_pretty(&manifest).map_err(|_| invalid("Cannot encode manifest"))?,
    );
    for (seq, refs) in manifest.sequences.iter().zip(&anim.sequences) {
        for (i, &r) in refs.iter().enumerate() {
            files.insert(
                format!("{}/{i:03}.png", seq.id),
                png::encode(&anim.frames[r], anim.model, palette.as_ref())?,
            );
        }
    }
    Ok(files)
}
pub fn import_directory(files: &BTreeMap<String, Vec<u8>>) -> Result<(Animation, Manifest), Error> {
    let source = files
        .get("manifest.json")
        .ok_or_else(|| invalid("PNG directory has no manifest.json"))?;
    let mut manifest: Manifest = serde_json::from_slice(source).map_err(|_| invalid("Invalid animation manifest"))?;
    manifest.validate()?;
    let mut anim = Animation {
        sequences: vec![Vec::new(); manifest.sequences.len()],
        ..Animation::default()
    };
    let mut initialized = false;
    for (s, seq) in manifest.sequences.iter().enumerate() {
        for (i, &[x, y]) in seq.offsets.iter().enumerate() {
            let name = format!("{}/{i:03}.png", seq.id);
            let bytes = files
                .get(&name)
                .ok_or_else(|| Error::Invalid(format!("PNG directory is missing referenced PNG at {name}")))?;
            let decoded = Png::open(bytes.clone())?.decode()?;
            if !initialized {
                anim.model = decoded.model;
                anim.palette = decoded.palette;
                initialized = true;
            } else if anim.model != decoded.model {
                return Err(invalid("PNG directory mixes colour models"));
            } else if anim
                .palette
                .as_ref()
                .zip(decoded.palette.as_ref())
                .is_some_and(|(a, b)| a.iter().zip(b).any(|(a, b)| a[..3] != b[..3]))
            {
                return Err(invalid("PNG frame uses a different palette"));
            }
            let mut frame = decoded.frame;
            frame.offset_x = x;
            frame.offset_y = y;
            anim.sequences[s].push(anim.frames.len());
            anim.frames.push(frame);
            anim.validate()?;
        }
    }
    if anim.model == ColourModel::Rgba {
        manifest.meta.source_format = "bamv2".into();
    } else if manifest.meta.source_format == "bamv2" {
        manifest.meta.source_format = "bam".into();
    }
    // Manifest transparency is authoritative for indexed interchange; palette alpha is not part of its model.
    if let Some(palette) = &mut anim.palette {
        for colour in palette {
            colour[3] = 255;
        }
    }
    anim.fps = manifest.meta.fps.unwrap_or(0);
    anim.action_frame = manifest.meta.action_frame.unwrap_or(0);
    if let Some(x) = &manifest.meta.dir_offsets_x {
        for (a, b) in anim.direction_x.iter_mut().zip(x) {
            *a = *b;
        }
    }
    if let Some(y) = &manifest.meta.dir_offsets_y {
        for (a, b) in anim.direction_y.iter_mut().zip(y) {
            *a = *b;
        }
    }
    Ok((anim, manifest))
}
/// ART1 transports named owned artifacts without JSON byte arrays.
pub fn pack_files(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, Error> {
    let mut out = b"ART1".to_vec();
    out.extend(u32::try_from(files.len()).map_err(|_| Error::TooLarge)?.to_le_bytes());
    for (name, bytes) in files {
        out.extend(u32::try_from(name.len()).map_err(|_| Error::TooLarge)?.to_le_bytes());
        out.extend(u32::try_from(bytes.len()).map_err(|_| Error::TooLarge)?.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(bytes);
    }
    Ok(out)
}
pub fn unpack_files(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    if bytes.get(..4) != Some(b"ART1") {
        return Err(invalid("Invalid artifact packet"));
    }
    fn word(b: &[u8], at: usize) -> Result<usize, Error> {
        let b = b
            .get(at..at.checked_add(4).ok_or(Error::TooLarge)?)
            .ok_or_else(|| invalid("Truncated artifact word"))?;
        usize::try_from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])).map_err(|_| Error::TooLarge)
    }
    let count = word(bytes, 4)?;
    let mut at = 8_usize;
    let mut files = BTreeMap::new();
    for _ in 0..count {
        let names = word(bytes, at)?;
        let size = word(bytes, at.checked_add(4).ok_or(Error::TooLarge)?)?;
        at = at.checked_add(8).ok_or(Error::TooLarge)?;
        let name_end = at.checked_add(names).ok_or(Error::TooLarge)?;
        let end = name_end.checked_add(size).ok_or(Error::TooLarge)?;
        let name = std::str::from_utf8(
            bytes
                .get(at..name_end)
                .ok_or_else(|| invalid("Truncated artifact name"))?,
        )
        .map_err(|_| invalid("Artifact name is not UTF-8"))?
        .to_owned();
        let data = bytes
            .get(name_end..end)
            .ok_or_else(|| invalid("Truncated artifact data"))?
            .to_vec();
        if files.insert(name, data).is_some() {
            return Err(invalid("Duplicate artifact name"));
        }
        at = end;
    }
    if at != bytes.len() {
        return Err(invalid("Trailing artifact packet data"));
    }
    Ok(files)
}
