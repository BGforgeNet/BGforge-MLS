#![expect(
    clippy::unwrap_used,
    reason = "Fixture setup and assertions fail immediately on invalid input or command output"
)]
#[path = "../src/fallout.rs"]
mod fallout;

use dat3_core::{
    ArchiveFormat, DatArchive,
    common::{CaseMode, CompressionLevel},
};
use image_core::{
    Animation,
    interchange::{self, Meta},
};
use image_fallout::{frm, pal};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("BGFORGE_IMAGE_TEST_OUTPUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp"));
        assert!(root.is_absolute());
        fs::create_dir_all(&root).unwrap();
        let path = root.join(format!(
            "G-dat-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fgimg")).args(args).output().unwrap()
}
fn fixture() -> Vec<u8> {
    let hex = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../image-fallout/tests/fixtures/aliased-tail.frm.hex"),
    )
    .unwrap();
    let hex = hex.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}
fn frm_at(fps: u16) -> Vec<u8> {
    let mut model = frm::Frm::open(fixture()).unwrap().animation().unwrap();
    model.fps = fps;
    frm::encode(&model).unwrap()
}
fn archive(root: &Path, name: &str, files: &[(&str, u16)]) {
    let mut archive = DatArchive::new(ArchiveFormat::Dat2);
    for &(path, fps) in files {
        archive
            .insert(
                path,
                frm_at(fps),
                CompressionLevel::new(6).unwrap(),
                CaseMode::Sensitive,
            )
            .unwrap();
    }
    archive.save(root.join(name)).unwrap();
}

#[test]
fn reads_archives_and_loose_overrides_without_changing_the_install() {
    let s = Scratch::new();
    archive(
        &s.0,
        "master.dat",
        &[("ART\\ITEMS\\ARCH.FRM", 1), ("art/items/loose.frm", 1)],
    );
    archive(
        &s.0,
        "critter.dat",
        &[("art/items/arch.frm", 2), ("art/items/loose.frm", 2)],
    );
    archive(&s.0, "patch000.dat", &[("art/items/arch.frm", 3)]);
    // A gap ends the numbered patch sequence, so this archive cannot win.
    archive(&s.0, "patch002.dat", &[("art/items/arch.frm", 99)]);
    fs::write(s.0.join("fallout2.cfg"),"[system]\nmaster_dat=MASTER.DAT\ncritter_dat=CRITTER.DAT\nmaster_patches=MasterData\ncritter_patches=CritterData\nf2_res_dat=\n").unwrap();
    for (name, fps) in [("CritterData", 4), ("MasterData", 5)] {
        let dir = s.0.join(name).join("art/items");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("loose.frm"), frm_at(fps)).unwrap();
    }
    let game = fallout::FalloutGame::open(&s.0).unwrap();
    let preserved = [
        "master.dat",
        "critter.dat",
        "patch000.dat",
        "patch002.dat",
        "fallout2.cfg",
        "MasterData/art/items/loose.frm",
        "CritterData/art/items/loose.frm",
    ]
    .map(|name| {
        let path = s.0.join(name);
        let bytes = fs::read(&path).unwrap();
        (path, bytes)
    });
    assert_eq!(game.list(), ["art/items/arch.frm", "art/items/loose.frm"]);
    assert_eq!(game.read("ART\\ITEMS\\ARCH.FRM").unwrap(), frm_at(3));
    assert_eq!(game.read("art/items/loose.frm").unwrap(), frm_at(5));
    let info = cli(&["inspect", "--game", text(&s.0), "--json"]);
    assert!(info.status.success(), "{}", String::from_utf8_lossy(&info.stderr));
    let info: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    assert_eq!(info["family"], "fallout");
    assert_eq!(
        info["resources"],
        serde_json::json!(["art/items/arch.frm", "art/items/loose.frm"])
    );
    let out = s.0.join("export");
    let result = cli(&[
        "export",
        "art/items/arch.frm",
        text(&out),
        "--game",
        text(&s.0),
        "--json",
    ]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["meta"]["fps"], 3);
    for (path, bytes) in preserved {
        assert_eq!(fs::read(&path).unwrap(), bytes, "{}", path.display());
    }
}

fn contents(a: &Animation) -> Vec<Vec<image_core::Frame>> {
    a.sequences
        .iter()
        .map(|refs| refs.iter().map(|&i| a.frames[i].clone()).collect())
        .collect()
}
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, path: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn roundtrip(game: &fallout::FalloutGame, name: &str, root: &Path) -> Result<()> {
    let bytes = game.read(name)?;
    let input = root.join("input.frm");
    let directory = root.join("export");
    let output = root.join("output.frm");
    fs::write(&input, &bytes)?;
    let result = cli(&["export", text(&input), text(&directory), "--json"]);
    if !result.status.success() {
        return Err(format!("export: {}", String::from_utf8_lossy(&result.stderr)).into());
    }
    let document = frm::Frm::open(bytes)?;
    let mut original = document.animation()?;
    original.palette = pal::Pal::open(pal::DEFAULT_BYTES.to_vec(), false)?.palette().copied();
    let meta = Meta {
        source_format: "frm".into(),
        fps: Some(original.fps),
        action_frame: Some(original.action_frame),
        direction_layout: Some("frm6".into()),
        frm_version: Some(4),
        dir_offsets_x: Some(original.direction_x.to_vec()),
        dir_offsets_y: Some(original.direction_y.to_vec()),
        ..Meta::default()
    };
    // The editor's PNG directory operation is this shared exporter with its active Fallout palette.
    let expected = interchange::export_directory(&original, &meta, &frm::FACINGS.map(String::from))?;
    if tree(&directory) != expected {
        return Err("directory bytes differ from the shared editor exporter".into());
    }
    let result = cli(&["import", text(&directory), "frm", text(&output), "--json"]);
    if !result.status.success() {
        return Err(format!("import: {}", String::from_utf8_lossy(&result.stderr)).into());
    }
    let imported = frm::Frm::open(fs::read(output)?)?.animation()?;
    if contents(&original) != contents(&imported)
        || (
            original.fps,
            original.action_frame,
            original.direction_x,
            original.direction_y,
        ) != (
            imported.fps,
            imported.action_frame,
            imported.direction_x,
            imported.direction_y,
        )
    {
        return Err("FRM content changed".into());
    }
    Ok(())
}

#[test]
fn fallout_install_every_frm_interchange_roundtrip() {
    let Some(root) = std::env::var_os("BGFORGE_FALLOUT_GAME") else {
        eprintln!("SKIP Fallout DAT corpus: BGFORGE_FALLOUT_GAME is unset");
        return;
    };
    let game = fallout::FalloutGame::open(Path::new(&root)).unwrap();
    let names = game
        .list()
        .into_iter()
        .filter(|name| fallout::is_frame(name))
        .collect::<Vec<_>>();
    assert!(!names.is_empty());
    let s = Scratch::new();
    let mut passed = 0;
    let mut failures = Vec::new();
    eprintln!("Fallout frame inventory: {} resources", names.len());
    for (index, name) in names.iter().enumerate() {
        if index.is_multiple_of(100) {
            eprintln!(
                "Fallout progress: {index}/{}; passed={passed}; failures={}",
                names.len(),
                failures.len()
            );
        }
        let case = s.0.join("case");
        fs::create_dir(&case).unwrap();
        match roundtrip(&game, name, &case) {
            Ok(()) => passed += 1,
            Err(error) => failures.push(format!("{name}: {error}")),
        }
        fs::remove_dir_all(case).unwrap();
    }
    eprintln!(
        "Fallout round trips and shared-export byte matches: {passed}/{}; failures: {}",
        names.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
