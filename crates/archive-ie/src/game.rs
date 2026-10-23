//! The install's resource namespace, resolved as WeiDU resolves it: loose files in `<game>/override` win over the
//! BIFs, and among KEY entries for one (resref, type) the last wins. Built once at open; BIFs open on first read.

use std::{
    cell::OnceCell,
    collections::HashMap,
    io,
    path::{Path, PathBuf},
};

use crate::{
    Error, FileSystem,
    bif::Bif,
    key::{self, Key},
    resource_type,
};

/// Where a resource's winning copy comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A loose file in `override`, by its on-disk name.
    Override(String),
    /// A BIF, by its index in the KEY's BIF table.
    Bif(usize),
}

/// One resolvable resource and where its winner lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRef {
    /// Upper-cased name.
    pub resref: String,
    /// Resource type.
    pub ty: u16,
    /// The winner's home.
    pub origin: Origin,
}

/// A resource's physical home, resolved enough for a caller to read it without the [`Game`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A loose file.
    File(PathBuf),
    /// An entry in an installed BIF; `tileset` says which of the BIF's two tables `entry` indexes.
    Bif {
        /// The archive.
        archive: PathBuf,
        /// The file or tileset index.
        entry: u32,
        /// Whether `entry` is a tileset index.
        tileset: bool,
    },
}

#[derive(Debug, Clone, Copy)]
struct Biffed {
    bif_index: usize,
    file_index: u32,
    tileset_index: u32,
}

#[derive(Debug)]
struct Entry {
    resref: String,
    ty: u16,
    loose: Option<(String, PathBuf)>,
    biffed: Option<Biffed>,
}

/// An open install. `F` is the host's file access.
#[derive(Debug)]
pub struct Game<F: FileSystem> {
    fs: F,
    dir: PathBuf,
    key: Key,
    key_file: String,
    entries: HashMap<(String, u16), Entry>,
    bif_roots: Vec<String>,
    bif_paths: Vec<OnceCell<Option<PathBuf>>>,
    bifs: Vec<OnceCell<Bif>>,
}

/// Resolves `name` in `dir`, allowing a case difference: the exact name answers first, so a correctly cased hit
/// costs one existence check and never lists the directory.
fn resolve_ci(fs: &impl FileSystem, dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if fs.exists(&exact) {
        return Some(exact);
    }
    let lower = name.to_lowercase();
    fs.list_dir(dir)
        .ok()?
        .into_iter()
        .find(|entry| entry.to_string_lossy().to_lowercase() == lower)
        .map(|entry| dir.join(entry))
}

/// A game-relative path leaving the install: a `..` segment, or a rooted or drive-rooted name. KEY-supplied BIF
/// names reach this from file bytes, and no real KEY uses either form.
fn escapes_game_dir(relative: &str) -> bool {
    let bytes = relative.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    relative.starts_with('/') || drive || relative.split(['/', '\\']).any(|segment| segment == "..")
}

/// Resolves a game-relative path segment by segment, case-insensitively; the game directory itself is no answer.
fn resolve_game_path(fs: &impl FileSystem, game: &Path, relative: &str) -> Option<PathBuf> {
    if escapes_game_dir(relative) {
        return None;
    }
    let mut current = game.to_path_buf();
    for segment in relative.split('/').filter(|s| !s.is_empty()) {
        current = resolve_ci(fs, &current, segment)?;
    }
    (current != game).then_some(current)
}

/// The `[Alias]` section's `HD0`-relative data folders from `baldur.ini`: their absolute Windows values do not
/// transfer, so each alias under `HD0` is reduced to its path below it.
fn ini_alias_roots(text: &str) -> Vec<String> {
    let mut alias: Vec<(String, String)> = Vec::new();
    let mut in_alias = false;
    for line in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        let trimmed = line.trim();
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
            && !section.is_empty()
        {
            in_alias = section.to_lowercase() == "alias";
            continue;
        }
        if !in_alias {
            continue;
        }
        let start = line.trim_start();
        let name_len = start.bytes().take_while(u8::is_ascii_alphanumeric).count();
        if name_len == 0 {
            continue;
        }
        let rest = start[name_len..].trim_start();
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        let Some(value) = rest.strip_prefix('=').map(str::trim) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        let name = start[..name_len].to_uppercase();
        match alias.iter_mut().find(|(known, _)| *known == name) {
            Some(slot) => slot.1 = value.to_string(),
            None => alias.push((name, value.to_string())),
        }
    }
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let Some(hd0) = alias.iter().find(|(name, _)| name == "HD0").map(|(_, v)| norm(v)) else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    for (name, value) in &alias {
        if name == "HD0" {
            continue;
        }
        let cd = norm(value);
        if let Some(below) = cd.strip_prefix(&format!("{hd0}/")) {
            roots.push(below.to_string());
        } else if cd == hd0 {
            roots.push(String::new());
        }
    }
    roots
}

/// The folders a KEY's BIF names are searched under, game root first, so a BIF present both loose and under a CD
/// folder resolves to the loose copy: `baldur.ini`'s aliases, then the engine's defaults.
fn bif_search_roots(fs: &impl FileSystem, game: &Path) -> Vec<String> {
    let mut roots = vec![String::new()];
    if let Some(ini) = resolve_ci(fs, game, "baldur.ini") {
        // An unreadable ini falls back to the defaults, as the engine does without one.
        if let Ok(bytes) = fs.read(&ini) {
            let text: String = bytes.iter().map(|&b| char::from(b)).collect();
            roots.extend(ini_alias_roots(&text));
        }
    }
    roots.extend(["data", "cache", "CD1", "CD2", "CD3", "CD4", "CD5", "CD6"].map(String::from));
    let mut unique: Vec<String> = Vec::with_capacity(roots.len());
    for root in roots {
        if !unique.contains(&root) {
            unique.push(root);
        }
    }
    unique
}

impl<F: FileSystem> Game<F> {
    /// Opens an install: parses `chitin.key` and lists `override`.
    ///
    /// # Errors
    /// [`Error::NoKey`] without a `chitin.key`; [`Error::Key`] for a malformed one; [`Error::Io`] when the KEY
    /// cannot be read or `override` cannot be listed (a plain file named `override` holds no overrides and is
    /// skipped).
    pub fn open(fs: F, game_dir: &Path) -> Result<Self, Error> {
        let key_path = resolve_ci(&fs, game_dir, "chitin.key").ok_or_else(|| Error::NoKey {
            game_dir: game_dir.to_path_buf(),
        })?;
        let key_bytes = fs.read(&key_path).map_err(|source| Error::Io {
            path: key_path.clone(),
            source,
        })?;
        let key = key::parse(&key_bytes)?;

        let mut entries: HashMap<(String, u16), Entry> = HashMap::new();
        for r in &key.resources {
            let biffed = Biffed {
                bif_index: r.bif_index,
                file_index: r.file_index,
                tileset_index: r.tileset_index,
            };
            entries
                .entry((r.resref.clone(), r.ty))
                .and_modify(|e| e.biffed = Some(biffed))
                .or_insert_with(|| Entry {
                    resref: r.resref.clone(),
                    ty: r.ty,
                    loose: None,
                    biffed: Some(biffed),
                });
        }

        if let Some(override_dir) = resolve_game_path(&fs, game_dir, "override") {
            let names = match fs.list_dir(&override_dir) {
                Ok(names) => names,
                Err(e) if e.kind() == io::ErrorKind::NotADirectory => Vec::new(),
                Err(source) => {
                    return Err(Error::Io {
                        path: override_dir,
                        source,
                    });
                }
            };
            for os_name in names {
                let name = os_name.to_string_lossy().into_owned();
                let Some(dot) = name.rfind('.').filter(|&dot| dot > 0) else {
                    continue;
                };
                let Some(ty) = resource_type::type_of(&name[dot + 1..]) else {
                    continue;
                };
                let resref = name[..dot].to_uppercase();
                let path = override_dir.join(&os_name);
                let entry = entries.entry((resref.clone(), ty)).or_insert_with(|| Entry {
                    resref,
                    ty,
                    loose: None,
                    biffed: None,
                });
                // Two names differing only in case: the first listed wins, as the TypeScript index orders them.
                if entry.loose.is_none() {
                    entry.loose = Some((name, path));
                }
            }
        }

        let bif_roots = bif_search_roots(&fs, game_dir);
        let bif_count = key.bifs.len();
        let key_file = key_path
            .file_name()
            .map_or_else(|| "chitin.key".to_owned(), |name| name.to_string_lossy().into_owned());
        Ok(Self {
            fs,
            dir: game_dir.to_path_buf(),
            key,
            key_file,
            entries,
            bif_roots,
            bif_paths: (0..bif_count).map(|_| OnceCell::new()).collect(),
            bifs: (0..bif_count).map(|_| OnceCell::new()).collect(),
        })
    }

    /// The parsed KEY.
    #[must_use]
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The game directory as given to [`Self::open`].
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The host's file access.
    #[must_use]
    pub fn fs(&self) -> &F {
        &self.fs
    }

    /// The KEY's file name as the install spells it (`chitin.key` in some case), relative to the game directory.
    #[must_use]
    pub fn key_file(&self) -> &str {
        &self.key_file
    }

    /// The install's `dialog.tlk`, relative to the game directory with `/` separators, resolved as WeiDU and the
    /// TypeScript `openGame` resolve it: under `lang/<dir>/` for the `lang_dir` `weidu.conf` names, else the first
    /// `lang/<dir>` in name order that holds one, else at the game root.
    #[must_use]
    pub fn tlk_path(&self) -> Option<String> {
        let has_tlk = |lang: &str| resolve_game_path(&self.fs, &self.dir, &format!("lang/{lang}/dialog.tlk"));
        let configured = resolve_ci(&self.fs, &self.dir, "weidu.conf")
            .and_then(|conf| self.fs.read(&conf).ok())
            .and_then(|text| {
                String::from_utf8_lossy(&text).lines().find_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    (key.trim().eq_ignore_ascii_case("lang_dir")).then(|| value.trim().to_owned())
                })
            });
        let mut langs: Vec<String> = resolve_game_path(&self.fs, &self.dir, "lang")
            .and_then(|dir| self.fs.list_dir(&dir).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        langs.sort();
        let found = configured
            .into_iter()
            .chain(langs)
            .find_map(|lang| has_tlk(&lang))
            .or_else(|| resolve_game_path(&self.fs, &self.dir, "dialog.tlk"))?;
        let relative = found.strip_prefix(&self.dir).ok()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    /// Every resolvable resource, winner per (resref, type), in no particular order.
    #[must_use]
    pub fn list(&self) -> Vec<ResourceRef> {
        self.entries
            .values()
            .filter_map(|e| {
                let origin = match (&e.loose, e.biffed) {
                    (Some((name, _)), _) => Origin::Override(name.clone()),
                    (None, Some(b)) => Origin::Bif(b.bif_index),
                    (None, None) => return None,
                };
                Some(ResourceRef {
                    resref: e.resref.clone(),
                    ty: e.ty,
                    origin,
                })
            })
            .collect()
    }

    fn entry(&self, resref: &str, ty: u16) -> Option<&Entry> {
        self.entries.get(&(resref.to_uppercase(), ty))
    }

    /// The installed path of the KEY's BIF `index`, searched under every data folder; `None` when no folder holds
    /// it (some KEYs name developer archives that never shipped) or the name leaves the game directory.
    fn bif_path(&self, index: usize) -> Option<&Path> {
        let cell = self.bif_paths.get(index)?;
        cell.get_or_init(|| {
            let name = &self.key.bifs.get(index)?.name;
            self.bif_roots.iter().find_map(|root| {
                let relative = if root.is_empty() {
                    name.clone()
                } else {
                    format!("{root}/{name}")
                };
                resolve_game_path(&self.fs, &self.dir, &relative)
            })
        })
        .as_deref()
    }

    fn bif(&self, index: usize) -> Result<(&Bif, &Path), Error> {
        let (Some(cell), Some(entry)) = (self.bifs.get(index), self.key.bifs.get(index)) else {
            return Err(Error::Key {
                reason: format!("BIF index {index} out of range"),
            });
        };
        let Some(path) = self.bif_path(index) else {
            return Err(if escapes_game_dir(&entry.name) {
                Error::BifOutsideGame {
                    name: entry.name.clone(),
                }
            } else {
                Error::BifMissing {
                    name: entry.name.clone(),
                }
            });
        };
        if let Some(bif) = cell.get() {
            return Ok((bif, path));
        }
        let opened = Bif::open(&self.fs, path)?;
        Ok((cell.get_or_init(|| opened), path))
    }

    /// Whether the resource can be read: a loose override, or a winning BIF that is installed.
    #[must_use]
    pub fn can_read(&self, resref: &str, ty: u16) -> bool {
        match self.entry(resref, ty) {
            Some(Entry { loose: Some(_), .. }) => true,
            Some(Entry {
                loose: None,
                biffed: Some(b),
                ..
            }) => self.bif_path(b.bif_index).is_some(),
            _ => false,
        }
    }

    /// Where the winning copy lives; `None` exactly where [`Self::can_read`] is false.
    #[must_use]
    pub fn locate(&self, resref: &str, ty: u16) -> Option<Location> {
        let entry = self.entry(resref, ty)?;
        if let Some((_, path)) = &entry.loose {
            return Some(Location::File(path.clone()));
        }
        let b = entry.biffed?;
        let tileset = ty == resource_type::TIS;
        Some(Location::Bif {
            archive: self.bif_path(b.bif_index)?.to_path_buf(),
            entry: if tileset { b.tileset_index } else { b.file_index },
            tileset,
        })
    }

    /// The winning copy's bytes.
    ///
    /// # Errors
    /// [`Error::NotFound`] for an unknown resource; [`Error::BifMissing`] or [`Error::BifOutsideGame`] when the
    /// winning BIF cannot be reached; [`Error::Bif`] or [`Error::Io`] when it cannot be read.
    pub fn read(&self, resref: &str, ty: u16) -> Result<Vec<u8>, Error> {
        let not_found = || Error::NotFound {
            resref: resref.to_string(),
            ty,
        };
        let entry = self.entry(resref, ty).ok_or_else(not_found)?;
        if let Some((_, path)) = &entry.loose {
            return self.fs.read(path).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            });
        }
        let b = entry.biffed.ok_or_else(not_found)?;
        let (bif, path) = self.bif(b.bif_index)?;
        if ty == resource_type::TIS {
            bif.read_tileset(&self.fs, path, b.tileset_index)
        } else {
            bif.read_file(&self.fs, path, b.file_index)
        }
    }

    /// The opened archive behind a BIF index, for a caller that needs its shape.
    ///
    /// # Errors
    /// As [`Self::read`] for the archive.
    pub fn archive(&self, index: usize) -> Result<&Bif, Error> {
        self.bif(index).map(|(bif, _)| bif)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_roots_are_relative_to_hd0() {
        let ini = "[Program Options]\r\nx=1\r\n[Alias]\r\nHD0:=C:\\games\\bg2\r\nCD1:=C:\\games\\bg2\\data\\\r\nCD2 := C:\\games\\bg2\r\nCD3:=D:\\elsewhere\r\n[Game Options]\r\nCD4:=C:\\games\\bg2\\cache\r\n";
        assert_eq!(ini_alias_roots(ini), vec!["data".to_string(), String::new()]);
    }

    #[test]
    fn alias_roots_need_hd0() {
        assert_eq!(ini_alias_roots("[Alias]\nCD1:=C:\\x\\data\n"), Vec::<String>::new());
    }

    #[test]
    fn escaping_names_are_refused() {
        assert!(escapes_game_dir("../x.bif"));
        assert!(escapes_game_dir("data\\..\\x.bif"));
        assert!(escapes_game_dir("/abs/x.bif"));
        assert!(escapes_game_dir("c:x.bif"));
        assert!(!escapes_game_dir("data/x..bif"));
    }
}
