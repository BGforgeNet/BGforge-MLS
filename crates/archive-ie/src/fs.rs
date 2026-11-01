use std::{ffi::OsString, io, path::Path};

/// The read half of the file access the core needs; the host implements it (with `std::fs` natively).
pub trait FileSystem {
    /// The whole file.
    ///
    /// # Errors
    /// Any I/O error reading `path`.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// `len` bytes from `offset`; a short file is an error, not a short read.
    ///
    /// # Errors
    /// Any I/O error, or the file ending before `offset + len`.
    fn read_range(&self, path: &Path, offset: u64, len: usize) -> io::Result<Vec<u8>>;

    /// The entry names of a directory, in the order the host lists them.
    ///
    /// # Errors
    /// Any I/O error listing `path`; a path that is not a directory is [`io::ErrorKind::NotADirectory`].
    fn list_dir(&self, path: &Path) -> io::Result<Vec<OsString>>;

    /// Whether `path` names an existing file or directory.
    fn exists(&self, path: &Path) -> bool;
}
