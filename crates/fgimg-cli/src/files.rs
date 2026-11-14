use crate::Result;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
};

pub(crate) fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()).into())
}

pub(crate) fn safe(name: &str) -> Result<()> {
    if name.is_empty()
        || name.contains('\\')
        || name.contains(':')
        || Path::new(name).components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!("unsafe relative artifact path: {name}").into());
    }
    Ok(())
}

pub(crate) fn load(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err("interchange directories must not contain symbolic links".into());
            }
            if kind.is_dir() {
                visit(root, &entry.path(), out)?;
            } else if kind.is_file() {
                let key = entry.path().strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                safe(&key)?;
                out.insert(key, read(&entry.path())?);
            }
        }
        Ok(())
    }
    if fs::symlink_metadata(root)?.file_type().is_symlink() {
        return Err("interchange root must not be a symbolic link".into());
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files)?;
    Ok(files)
}

pub(crate) fn save(root: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    for name in files.keys() {
        safe(name)?;
    }
    // Refuse an existing destination so stale PNGs and texture pages cannot join a new export.
    fs::create_dir(root)?;
    for (name, bytes) in files {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
    }
    Ok(())
}

pub(crate) fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    Ok(())
}
