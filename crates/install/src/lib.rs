#![warn(
    missing_docs,
    unreachable_pub,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc
)]
//! Staging and placement for a WeiDU component the core installs: writes are staged per resource, validated as a
//! whole, then placed with WeiDU-format bookkeeping (`UNINSTALL.<n>`, `MAPPINGS.<n>` and backup copies), so WeiDU's
//! own uninstall and failed-component rollback restore the install.

use std::{
    collections::{BTreeMap, HashSet},
    fmt, io,
    path::{Path, PathBuf},
};

use archive_ie::{FileSystem, Game, Location, resource_type};

/// WeiDU's separator between a target and its backup on a `MAPPINGS.<n>` line.
const MAPPINGS_SEPARATOR: &str = "TB#\"SPACE\"";

/// The write half of the file access placement needs; the host implements it with the read half.
pub trait FileSystemWrite: FileSystem {
    /// Creates or truncates `path` and writes `bytes`.
    ///
    /// # Errors
    /// Any I/O error.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Appends `bytes` to `path` (created if absent) and flushes them to the operating system before returning, so
    /// a process killed after the call leaves them in the file.
    ///
    /// # Errors
    /// Any I/O error.
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Copies `from` to `to`, replacing `to`.
    ///
    /// # Errors
    /// Any I/O error.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Creates `path` and its missing parents.
    ///
    /// # Errors
    /// Any I/O error.
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
}

/// One staged write: where it goes, relative to the game directory with `/` separators, and the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    /// Resource type.
    pub ty: u16,
    /// Target path relative to the game directory, as the bookkeeping lines spell it.
    pub target: String,
    /// The new content.
    pub bytes: Vec<u8>,
}

/// The writes a component intends, keyed by (upper-cased resref, type); a later stage of the same key replaces
/// the earlier one, so a resource is written once whatever the mod did to it. Files that are not resources
/// (`dialog.tlk`, `chitin.key`) are staged by their target path the same way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Staging {
    entries: BTreeMap<(String, u16), Staged>,
    files: BTreeMap<String, Vec<u8>>,
}

/// The host's per-format check of one staged document (type, bytes): the message of the first structural error.
pub type Validator<'a> = dyn Fn(u16, &[u8]) -> Result<(), String> + 'a;

/// A staged document refused by the host's validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// Upper-cased resref.
    pub resref: String,
    /// Resource type.
    pub ty: u16,
    /// The validator's message.
    pub message: String,
}

impl Staging {
    /// Stages `bytes` for (resref, type) at `target`, replacing an earlier stage of the same key.
    pub fn stage(&mut self, resref: &str, ty: u16, target: String, bytes: Vec<u8>) {
        self.entries
            .insert((resref.to_uppercase(), ty), Staged { ty, target, bytes });
    }

    /// The staged writes, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Staged)> {
        self.entries
            .iter()
            .map(|((resref, _), staged)| (resref.as_str(), staged))
    }

    /// Stages a whole file that is not a resource at `target`, replacing an earlier stage of it.
    pub fn stage_file(&mut self, target: String, bytes: Vec<u8>) {
        self.files.insert(target, bytes);
    }

    /// Every staged write as (target, bytes): the resources in key order, then the files in target order.
    pub fn targets(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.entries
            .values()
            .map(|staged| (staged.target.as_str(), staged.bytes.as_slice()))
            .chain(
                self.files
                    .iter()
                    .map(|(target, bytes)| (target.as_str(), bytes.as_slice())),
            )
    }

    /// How many resources and files are staged.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len() + self.files.len()
    }

    /// Whether nothing is staged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.files.is_empty()
    }

    /// One staged write, by (resref, type) in any case.
    #[must_use]
    pub fn get(&self, resref: &str, ty: u16) -> Option<&Staged> {
        self.entries.get(&(resref.to_uppercase(), ty))
    }

    /// Mutable access to one staged write, for a host's test-only corruption of staged bytes.
    pub fn get_mut(&mut self, resref: &str, ty: u16) -> Option<&mut Staged> {
        self.entries.get_mut(&(resref.to_uppercase(), ty))
    }

    /// Runs the host's validator over every staged document and returns every refusal; any refusal means the
    /// component must not place anything.
    pub fn validate_all(&self, check: &Validator<'_>) -> Vec<Refusal> {
        self.entries
            .iter()
            .filter_map(|((resref, ty), staged)| {
                check(*ty, &staged.bytes).err().map(|message| Refusal {
                    resref: resref.clone(),
                    ty: *ty,
                    message,
                })
            })
            .collect()
    }
}

/// The target a write to (resref, type) goes to: the loose `override` file already there, under its on-disk name,
/// or `override/<RESREF>.<EXT>` in upper case, the name WeiDU's `COPY_EXISTING` gives a biffed resource.
///
/// # Errors
/// [`PlaceError::Target`] for a type without a known extension.
pub fn target_for<F: FileSystem>(game: &Game<F>, resref: &str, ty: u16) -> Result<String, PlaceError> {
    if let Some(Location::File(path)) = game.locate(resref, ty)
        && let Ok(relative) = path.strip_prefix(game.dir())
    {
        return Ok(relative.to_string_lossy().replace('\\', "/"));
    }
    let ext = resource_type::ext_of(ty).ok_or_else(|| PlaceError::Target {
        resref: resref.to_string(),
        ty,
    })?;
    Ok(format!("override/{}.{}", resref.to_uppercase(), ext.to_uppercase()))
}

/// Why placement stopped. Every file placed before the error has its bookkeeping written, so WeiDU's rollback
/// restores exactly those.
#[derive(Debug)]
pub enum PlaceError {
    /// The component's `UNINSTALL.<n>` is absent: WeiDU did not start this component with that backup directory.
    NotInComponent {
        /// The expected file.
        uninstall: PathBuf,
    },
    /// A file operation failed.
    Io {
        /// What was being done.
        action: String,
        /// The host's error.
        source: io::Error,
    },
    /// No target name could be derived.
    Target {
        /// The resource.
        resref: String,
        /// Its type.
        ty: u16,
    },
    /// The test-only failure point was reached after this many files.
    Simulated {
        /// Files placed before stopping.
        placed: usize,
    },
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInComponent { uninstall } => write!(
                f,
                "{} is absent: not running inside the WeiDU component this backup directory belongs to",
                uninstall.display()
            ),
            Self::Io { action, .. } => write!(f, "{action} failed"),
            Self::Target { resref, ty } => write!(f, "no file extension for {resref} (type {ty:#x})"),
            Self::Simulated { placed } => write!(f, "simulated failure after {placed} files"),
        }
    }
}

impl std::error::Error for PlaceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::NotInComponent { .. } | Self::Target { .. } | Self::Simulated { .. } => None,
        }
    }
}

/// Where placement writes its bookkeeping: the component's backup directory relative to the game directory, as
/// WeiDU computes it from the tp2's `BACKUP` line and the component number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// `<BACKUP>/<n>`, relative to the game directory, `/`-separated.
    pub backup_dir: String,
    /// The component number.
    pub number: u32,
}

fn io_error(action: String) -> impl FnOnce(io::Error) -> PlaceError {
    |source| PlaceError::Io { action, source }
}

/// The backup copy's name: the target's basename, or, when that is taken in the backup directory, the target path
/// with `/`, `\` and `:` replaced by `.`.
fn backup_name(fs: &impl FileSystem, backup_abs: &Path, backup_dir: &str, target: &str) -> String {
    let basename = target.rsplit(['/', '\\']).next().unwrap_or(target);
    if fs.exists(&backup_abs.join(basename)) {
        format!("{backup_dir}/{}", target.replace(['/', '\\', ':'], "."))
    } else {
        format!("{backup_dir}/{basename}")
    }
}

/// Places every staged write into the game with WeiDU's bookkeeping, in WeiDU's order per file: the target's
/// `UNINSTALL.<n>` line, flushed; then, only if the target exists, its `MAPPINGS.<n>` line, flushed, and the backup
/// copy; then the new content. A target already listed in `UNINSTALL.<n>` keeps its first backup and gets no second
/// line, as WeiDU records a target once per component. `fail_after` (tests only) stops with
/// [`PlaceError::Simulated`] once that many files are placed. Returns the number of files placed.
///
/// # Errors
/// [`PlaceError::NotInComponent`] when `UNINSTALL.<n>` is absent; [`PlaceError::Io`] when a file operation fails;
/// [`PlaceError::Simulated`] at the test-only failure point.
pub fn place(
    fs: &impl FileSystemWrite,
    staging: &Staging,
    game_dir: &Path,
    component: &Component,
    fail_after: Option<usize>,
) -> Result<usize, PlaceError> {
    let backup_abs = game_dir.join(&component.backup_dir);
    let uninstall = backup_abs.join(format!("UNINSTALL.{}", component.number));
    let mappings = backup_abs.join(format!("MAPPINGS.{}", component.number));
    if !fs.exists(&uninstall) {
        return Err(PlaceError::NotInComponent { uninstall });
    }
    let listed = fs
        .read(&uninstall)
        .map_err(io_error(format!("reading {}", uninstall.display())))?;
    let mut recorded: HashSet<String> = String::from_utf8_lossy(&listed)
        .lines()
        .map(|line| line.replace('\\', "/").to_uppercase())
        .collect();

    let mut placed = 0;
    for (target, bytes) in staging.targets() {
        if fail_after == Some(placed) {
            return Err(PlaceError::Simulated { placed });
        }
        let target_abs = game_dir.join(target);
        if recorded.insert(target.replace('\\', "/").to_uppercase()) {
            fs.append(&uninstall, format!("{target}\n").as_bytes())
                .map_err(io_error(format!("appending to {}", uninstall.display())))?;
            if fs.exists(&target_abs) {
                let backup = backup_name(fs, &backup_abs, &component.backup_dir, target);
                fs.append(&mappings, format!("{target}{MAPPINGS_SEPARATOR}{backup}\n").as_bytes())
                    .map_err(io_error(format!("appending to {}", mappings.display())))?;
                fs.copy(&target_abs, &game_dir.join(&backup))
                    .map_err(io_error(format!("backing up {target}")))?;
            }
        }
        if let Some(parent) = target_abs.parent() {
            fs.create_dir_all(parent)
                .map_err(io_error(format!("creating {}", parent.display())))?;
        }
        fs.write(&target_abs, bytes)
            .map_err(io_error(format!("writing {target}")))?;
        placed += 1;
    }
    // Also after the last file, so a test can fail a component whose string table and KEY, placed last, are
    // already written.
    if fail_after == Some(placed) {
        return Err(PlaceError::Simulated { placed });
    }
    Ok(placed)
}
