//! Placement against WeiDU's own bookkeeping. `fixtures/weidu-copy/` holds the `UNINSTALL.0` and `MAPPINGS.0` WeiDU
//! 251 wrote for a one-component tp2 (`BACKUP ~bkoracle/backup~`) that `COPY`s three files into `override`:
//! `acidbl.itm` and `acidooz1.itm`, which existed, and `zzoracle.itm`, which did not.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use archive_ie::FileSystem;
use install::{Component, FileSystemWrite, PlaceError, Staging, place};

const ITM: u16 = 0x03ed;

#[derive(Default)]
struct MemFs {
    files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
}

impl MemFs {
    fn put(&self, path: &str, bytes: &[u8]) {
        self.files.borrow_mut().insert(PathBuf::from(path), bytes.to_vec());
    }

    fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(Path::new(path)).cloned()
    }

    fn text(&self, path: &str) -> String {
        String::from_utf8_lossy(&self.get(path).unwrap_or_default()).into_owned()
    }
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, path.display().to_string())
}

impl FileSystem for MemFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files.borrow().get(path).cloned().ok_or_else(|| not_found(path))
    }

    fn read_range(&self, path: &Path, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let bytes = self.read(path)?;
        let start = usize::try_from(offset).map_err(|_| not_found(path))?;
        bytes
            .get(start..start + len)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| not_found(path))
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<OsString>> {
        Ok(self
            .files
            .borrow()
            .keys()
            .filter_map(|f| f.strip_prefix(path).ok()?.components().next())
            .map(|c| c.as_os_str().to_os_string())
            .collect())
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.borrow().keys().any(|f| f.starts_with(path))
    }
}

impl FileSystemWrite for MemFs {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.files.borrow_mut().insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.files
            .borrow_mut()
            .entry(path.to_path_buf())
            .or_default()
            .extend_from_slice(bytes);
        Ok(())
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        let bytes = self.read(from)?;
        self.write(to, &bytes)
    }

    fn create_dir_all(&self, _path: &Path) -> io::Result<()> {
        Ok(())
    }
}

/// The oracle's install: two existing override files and the component's freshly truncated bookkeeping files, as
/// WeiDU leaves them when the component starts.
fn oracle_install() -> MemFs {
    let fs = MemFs::default();
    fs.put("/g/override/acidbl.itm", b"original acidbl");
    fs.put("/g/override/acidooz1.itm", b"original acidooz1");
    fs.put("/g/bkoracle/backup/0/UNINSTALL.0", b"");
    fs.put("/g/bkoracle/backup/0/MAPPINGS.0", b"");
    fs
}

fn component() -> Component {
    Component {
        backup_dir: "bkoracle/backup/0".to_owned(),
        number: 0,
    }
}

fn oracle_staging() -> Staging {
    let mut staging = Staging::default();
    staging.stage(
        "acidbl",
        ITM,
        "override/acidbl.itm".into(),
        b"oracle payload A\n".to_vec(),
    );
    staging.stage(
        "acidooz1",
        ITM,
        "override/acidooz1.itm".into(),
        b"oracle payload B\n".to_vec(),
    );
    staging.stage(
        "zzoracle",
        ITM,
        "override/zzoracle.itm".into(),
        b"oracle payload C\n".to_vec(),
    );
    staging
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/weidu-copy")
        .join(name);
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

#[test]
fn bookkeeping_equals_what_weidu_writes_for_the_same_three_files() {
    let fs = oracle_install();
    let placed = place(&fs, &oracle_staging(), Path::new("/g"), &component(), None);
    assert!(matches!(placed, Ok(3)), "{placed:?}");
    assert_eq!(fs.text("/g/bkoracle/backup/0/UNINSTALL.0"), fixture("UNINSTALL.0"));
    assert_eq!(fs.text("/g/bkoracle/backup/0/MAPPINGS.0"), fixture("MAPPINGS.0"));
    assert_eq!(fs.text("/g/bkoracle/backup/0/acidbl.itm"), "original acidbl");
    assert_eq!(fs.text("/g/bkoracle/backup/0/acidooz1.itm"), "original acidooz1");
    assert_eq!(fs.get("/g/bkoracle/backup/0/zzoracle.itm"), None);
    assert_eq!(fs.text("/g/override/zzoracle.itm"), "oracle payload C\n");
}

#[test]
fn a_failure_after_n_files_leaves_bookkeeping_for_exactly_those() {
    let fs = oracle_install();
    let placed = place(&fs, &oracle_staging(), Path::new("/g"), &component(), Some(1));
    assert!(matches!(placed, Err(PlaceError::Simulated { placed: 1 })), "{placed:?}");
    assert_eq!(fs.text("/g/bkoracle/backup/0/UNINSTALL.0"), "override/acidbl.itm\n");
    assert_eq!(
        fs.text("/g/bkoracle/backup/0/MAPPINGS.0"),
        "override/acidbl.itmTB#\"SPACE\"bkoracle/backup/0/acidbl.itm\n"
    );
    assert_eq!(fs.text("/g/override/acidbl.itm"), "oracle payload A\n");
    assert_eq!(fs.text("/g/override/acidooz1.itm"), "original acidooz1");
    assert_eq!(fs.get("/g/override/zzoracle.itm"), None);
}

#[test]
fn a_failure_after_every_file_comes_once_the_last_one_is_written() {
    let fs = oracle_install();
    let placed = place(&fs, &oracle_staging(), Path::new("/g"), &component(), Some(3));
    assert!(matches!(placed, Err(PlaceError::Simulated { placed: 3 })), "{placed:?}");
    assert_eq!(fs.text("/g/bkoracle/backup/0/UNINSTALL.0"), fixture("UNINSTALL.0"));
    assert_eq!(fs.text("/g/override/zzoracle.itm"), "oracle payload C\n");
}

#[test]
fn a_target_the_component_already_recorded_keeps_its_first_backup() {
    let fs = oracle_install();
    fs.put("/g/bkoracle/backup/0/UNINSTALL.0", b"override/ACIDBL.ITM\n");
    fs.put("/g/bkoracle/backup/0/acidbl.itm", b"the first original");
    let mut staging = Staging::default();
    staging.stage("acidbl", ITM, "override/acidbl.itm".into(), b"second write".to_vec());
    let placed = place(&fs, &staging, Path::new("/g"), &component(), None);
    assert!(matches!(placed, Ok(1)), "{placed:?}");
    assert_eq!(fs.text("/g/bkoracle/backup/0/UNINSTALL.0"), "override/ACIDBL.ITM\n");
    assert_eq!(fs.text("/g/bkoracle/backup/0/MAPPINGS.0"), "");
    assert_eq!(fs.text("/g/bkoracle/backup/0/acidbl.itm"), "the first original");
    assert_eq!(fs.text("/g/override/acidbl.itm"), "second write");
}

#[test]
fn a_taken_backup_name_falls_back_to_the_dotted_target_path() {
    let fs = oracle_install();
    fs.put("/g/bkoracle/backup/0/acidbl.itm", b"another file's backup");
    let mut staging = Staging::default();
    staging.stage("acidbl", ITM, "override/acidbl.itm".into(), b"new".to_vec());
    let placed = place(&fs, &staging, Path::new("/g"), &component(), None);
    assert!(matches!(placed, Ok(1)), "{placed:?}");
    assert_eq!(
        fs.text("/g/bkoracle/backup/0/MAPPINGS.0"),
        "override/acidbl.itmTB#\"SPACE\"bkoracle/backup/0/override.acidbl.itm\n"
    );
    assert_eq!(fs.text("/g/bkoracle/backup/0/override.acidbl.itm"), "original acidbl");
}

#[test]
fn placement_outside_a_started_component_is_refused() {
    let fs = MemFs::default();
    fs.put("/g/override/acidbl.itm", b"original acidbl");
    let placed = place(&fs, &oracle_staging(), Path::new("/g"), &component(), None);
    assert!(matches!(placed, Err(PlaceError::NotInComponent { .. })), "{placed:?}");
    assert_eq!(fs.text("/g/override/acidbl.itm"), "original acidbl");
}

#[test]
fn validation_reports_every_refused_document_and_a_restage_replaces() {
    let mut staging = oracle_staging();
    staging.stage("ACIDBL", ITM, "override/acidbl.itm".into(), b"bad".to_vec());
    assert_eq!(staging.len(), 3);
    let refusals = staging.validate_all(&|_, bytes| {
        if bytes == b"bad" {
            Err("broken".to_owned())
        } else {
            Ok(())
        }
    });
    assert_eq!(
        refusals
            .iter()
            .map(|r| (r.resref.as_str(), r.message.as_str()))
            .collect::<Vec<_>>(),
        vec![("ACIDBL", "broken")]
    );
}
