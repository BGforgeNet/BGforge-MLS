use std::{fmt, io, path::PathBuf};

/// Why an install, an archive or a resource could not be read.
#[derive(Debug)]
pub enum Error {
    /// A file the namespace needs could not be read or listed.
    Io {
        /// The file or directory.
        path: PathBuf,
        /// The host's error.
        source: io::Error,
    },
    /// The game directory has no `chitin.key`.
    NoKey {
        /// The game directory.
        game_dir: PathBuf,
    },
    /// `chitin.key` is not a KEY V1 file, or a table in it runs past the end of the file.
    Key {
        /// What is wrong.
        reason: String,
    },
    /// A BIF archive is malformed.
    Bif {
        /// The archive.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },
    /// A string table (`dialog.tlk`) is malformed, or an edit no longer fits its fields.
    Tlk {
        /// What is wrong.
        reason: String,
    },
    /// No resource of that name and type exists.
    NotFound {
        /// The resource name as asked.
        resref: String,
        /// The resource type.
        ty: u16,
    },
    /// The winning copy sits in a BIF that no data folder of the install holds.
    BifMissing {
        /// The archive name as the KEY spells it.
        name: String,
    },
    /// The KEY names a BIF outside the game directory (a `..` segment or a rooted path).
    BifOutsideGame {
        /// The archive name as the KEY spells it.
        name: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, .. } => write!(f, "{}: cannot read", path.display()),
            Self::NoKey { game_dir } => write!(f, "chitin.key not found in {}", game_dir.display()),
            Self::Key { reason } => write!(f, "chitin.key: {reason}"),
            Self::Bif { path, reason } => write!(f, "{}: {reason}", path.display()),
            Self::Tlk { reason } => write!(f, "dialog.tlk: {reason}"),
            Self::NotFound { resref, ty } => write!(f, "resource not found: {resref} (type {ty:#x})"),
            Self::BifMissing { name } => write!(f, "BIF file not found: {name}"),
            Self::BifOutsideGame { name } => write!(f, "refusing to load BIF outside the game directory: {name}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::NoKey { .. }
            | Self::Key { .. }
            | Self::Bif { .. }
            | Self::Tlk { .. }
            | Self::NotFound { .. }
            | Self::BifMissing { .. }
            | Self::BifOutsideGame { .. } => None,
        }
    }
}
