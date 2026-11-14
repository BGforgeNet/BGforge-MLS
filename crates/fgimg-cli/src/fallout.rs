//! Read-only Fallout namespace over the shared DAT and INI readers.
use dat3_core::{DatArchive, common::CaseMode};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug)]
enum Location {
    Archive { index: usize, name: String },
    Loose(PathBuf),
}

#[derive(Debug)]
pub(crate) struct FalloutGame {
    archives: Vec<DatArchive>,
    files: BTreeMap<String, Location>,
}

fn key(name: &str) -> String {
    name.replace('\\', "/").to_ascii_lowercase()
}

/// Resolves the spelling a case-insensitive install uses on a case-sensitive filesystem.
fn existing(path: &Path) -> Result<Option<PathBuf>> {
    if path.exists() {
        return Ok(Some(path.to_owned()));
    }
    let Some(parent) = path.parent() else {
        return Ok(None);
    };
    let Some(parent) = existing(parent)? else {
        return Ok(None);
    };
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return Ok(None);
    };
    let mut matches = Vec::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            matches.push(entry.path());
        }
    }
    match matches.len() {
        0 => Ok(None),
        1 => Ok(matches.pop()),
        _ => Err(format!("ambiguous install path: {}", path.display()).into()),
    }
}

fn configured(root: &Path, config: &formats_ie::ini::Document, name: &str, default: &str) -> PathBuf {
    let name = config.value("system", name).unwrap_or(default).replace('\\', "/");
    root.join(name)
}

impl FalloutGame {
    pub(crate) fn open(root: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let cfg = match existing(&root.join("fallout2.cfg"))? {
            Some(path) => Some(path),
            None => existing(&root.join("fallout.cfg"))?,
        };
        let bytes = cfg.map(fs::read).transpose()?.unwrap_or_default();
        let config = formats_ie::ini::Document::decode(&bytes);
        let mut game = Self {
            archives: Vec::new(),
            files: BTreeMap::new(),
        };
        for (name, default) in [("master_dat", "master.dat"), ("critter_dat", "critter.dat")] {
            let requested = configured(&root, &config, name, default);
            let path =
                existing(&requested)?.ok_or_else(|| format!("missing Fallout archive: {}", requested.display()))?;
            game.archive(&path)?;
        }
        let high_res = configured(&root, &config, "f2_res_dat", "f2_res.dat");
        if config.value("system", "f2_res_dat") != Some("")
            && let Some(path) = existing(&high_res)?
        {
            game.archive(&path)?;
        }
        // Numbered patch archives are consecutive. The first missing number ends the sequence.
        for number in 0..1000 {
            let Some(path) = existing(&root.join(format!("patch{number:03}.dat")))? else {
                break;
            };
            game.archive(&path)?;
        }
        // Loose master files win over loose critter files; both win over archive entries.
        for name in ["critter_patches", "master_patches"] {
            if config.value("system", name) == Some("") {
                continue;
            }
            if let Some(path) = existing(&configured(&root, &config, name, "data"))? {
                if path.is_dir() {
                    game.loose(&path, &path, &mut BTreeSet::new())?;
                } else {
                    game.archive(&path)?;
                }
            }
        }
        Ok(game)
    }

    fn archive(&mut self, path: &Path) -> Result<()> {
        let archive = DatArchive::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let index = self.archives.len();
        for name in archive.entry_names() {
            self.files.insert(key(&name), Location::Archive { index, name });
        }
        self.archives.push(archive);
        Ok(())
    }

    fn loose(&mut self, root: &Path, dir: &Path, seen: &mut BTreeSet<PathBuf>) -> Result<()> {
        let canonical = dir.canonicalize()?;
        if !seen.insert(canonical.clone()) {
            return Ok(());
        }
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                self.loose(root, &path, seen)?;
            } else if path.is_file() {
                let name = path.strip_prefix(root)?.to_string_lossy();
                self.files.insert(key(&name), Location::Loose(path));
            }
        }
        seen.remove(&canonical);
        Ok(())
    }

    pub(crate) fn list(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    pub(crate) fn read(&self, name: &str) -> Result<Vec<u8>> {
        match self
            .files
            .get(&key(name))
            .ok_or_else(|| format!("Fallout resource not found: {name}"))?
        {
            Location::Loose(path) => Ok(fs::read(path)?),
            Location::Archive { index, name } => self.archives[*index]
                .read(name, CaseMode::Sensitive)
                .map_err(|e| e.to_string().into()),
        }
    }
}

pub(crate) fn is_frame(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|s| {
        matches!(
            s.to_string_lossy().to_ascii_lowercase().as_str(),
            "frm" | "fr0" | "fr1" | "fr2" | "fr3" | "fr4" | "fr5"
        )
    })
}
