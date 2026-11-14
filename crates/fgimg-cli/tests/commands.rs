#![expect(
    clippy::unwrap_used,
    reason = "Test setup and assertions fail immediately on invalid fixtures or command output"
)]
use serde_json::Value;
use std::{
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
        fs::create_dir_all(&root).unwrap();
        let path = root.join(format!(
            "G-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        assert!(path.is_absolute());
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn fixture(&self, name: &str, source: &str) -> PathBuf {
        let hex = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(source)).unwrap();
        let hex = hex.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        let bytes = hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
            .collect::<Vec<_>>();
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fgimg")).args(args).output().unwrap()
}
fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn success(args: &[&str]) -> Value {
    let out = cli(args);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn inspect_validate_export_import_frm() {
    let s = Scratch::new();
    let input = s.fixture("test.frm", "../image-fallout/tests/fixtures/aliased-tail.frm.hex");
    let info = success(&["inspect", text(&input), "--json"]);
    assert_eq!(info["format"], "frm");
    assert_eq!(info["cycles"].as_array().unwrap().len(), 6);
    let dir = s.0.join("export");
    success(&["export", text(&input), text(&dir), "--json"]);
    let output = s.0.join("out.frm");
    success(&["import", text(&dir), "frm", text(&output), "--json"]);
    let before = image_fallout::frm::Frm::open(fs::read(input).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    let after = image_fallout::frm::Frm::open(fs::read(output).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    for (a, b) in before.sequences.iter().zip(&after.sequences) {
        assert_eq!(
            a.iter().map(|&i| &before.frames[i]).collect::<Vec<_>>(),
            b.iter().map(|&i| &after.frames[i]).collect::<Vec<_>>()
        );
    }
    success(&["validate", text(&dir), "--json"]);
}

#[test]
fn bam_and_bamc_export_and_import() {
    let s = Scratch::new();
    let input = s.fixture("test.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let dir = s.0.join("export");
    success(&["export", text(&input), text(&dir), "--json"]);
    let output = s.0.join("out.bam");
    success(&["import", text(&dir), "bamc", text(&output), "--json"]);
    assert_eq!(&fs::read(&output).unwrap()[..8], b"BAMCV1  ");
    let info = success(&["inspect", text(&output), "--json"]);
    assert_eq!(info["format"], "bamc");
    let source = image_ie::bam::Bam::open(fs::read(input).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    let target = image_ie::bam::Bam::open(fs::read(output).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    for (a, b) in source.sequences.iter().zip(&target.sequences) {
        assert_eq!(
            a.iter().map(|&i| &source.frames[i]).collect::<Vec<_>>(),
            b.iter().map(|&i| &target.frames[i]).collect::<Vec<_>>()
        );
    }
}

#[test]
fn refuses_bad_arguments_and_missing_content() {
    let out = cli(&["import"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("fgimg: usage:"));
    let out = cli(&["inspect", "missing.frm", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("fgimg: missing.frm:"));
}

#[test]
fn split_and_compose_frm_preserves_each_direction() {
    let s = Scratch::new();
    let input = s.fixture("test.frm", "../image-fallout/tests/fixtures/aliased-tail.frm.hex");
    let stem = s.0.join("part");
    success(&["split", "frm", text(&input), text(&stem), "--json"]);
    let paths = (0..6).map(|d| s.0.join(format!("part.fr{d}"))).collect::<Vec<_>>();
    let output = s.0.join("whole.frm");
    let mut args = vec!["compose", "frm", text(&output)];
    args.extend(paths.iter().map(|p| text(p)));
    args.push("--json");
    success(&args);
    let a = image_fallout::frm::Frm::open(fs::read(input).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    let b = image_fallout::frm::Frm::open(fs::read(output).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    for (a_refs, b_refs) in a.sequences.iter().zip(&b.sequences) {
        assert_eq!(
            a_refs.iter().map(|&i| &a.frames[i]).collect::<Vec<_>>(),
            b_refs.iter().map(|&i| &b.frames[i]).collect::<Vec<_>>()
        );
    }
}

#[test]
fn split_and_compose_bam_pair_and_convert_with_loss_report() {
    let s = Scratch::new();
    let input = s.fixture("test.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let mut a = image_ie::bam::Bam::open(fs::read(&input).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    a.sequences = vec![vec![0, 1]; 8];
    fs::write(
        &input,
        image_ie::bam::encode(&a, 7, &vec![false; a.frames.len()]).unwrap(),
    )
    .unwrap();
    let base = s.0.join("base.bam");
    let east = s.0.join("east.bam");
    success(&["split", "bam", text(&input), text(&base), text(&east), "--json"]);
    let output = s.0.join("whole.bam");
    success(&["compose", "bam", text(&output), text(&base), text(&east), "--json"]);
    let b = image_ie::bam::Bam::open(fs::read(&output).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    for refs in &b.sequences {
        assert_eq!(
            refs.iter().map(|&i| &b.frames[i]).collect::<Vec<_>>(),
            vec![&a.frames[0], &a.frames[1]]
        );
    }
    let v2 = s.0.join("v2.bam");
    let report = success(&["convert", text(&input), "bamv2", text(&v2), "--json"]);
    assert_eq!(report["lossless"], false);
    assert_eq!(
        report["losses"].as_array().unwrap().last().unwrap()["kind"],
        "texture-compression"
    );
    let info = success(&["inspect", text(&v2), "--json"]);
    assert_eq!(info["format"], "bamv2");
    assert_eq!(info["cycles"].as_array().unwrap().len(), 8);
}

#[test]
fn inspect_committed_palette_png_bmp_and_bamc() {
    let s = Scratch::new();
    for (name, fixture, format) in [
        ("test.pal", "../image-fallout/tests/fixtures/palette.pal.hex", "pal"),
        ("test.png", "../image-core/tests/fixtures/rgba-stored.png.hex", "png"),
        ("test.bmp", "../image-ie/tests/fixtures/rgb24.bmp.hex", "bmp"),
        ("test.bam", "../image-ie/tests/fixtures/stored.bamc.hex", "bamc"),
    ] {
        let input = s.fixture(name, fixture);
        let info = success(&["inspect", text(&input), "--json"]);
        assert_eq!(info["format"], format);
    }
}

#[test]
fn refuses_overwrite_and_path_traversal() {
    let s = Scratch::new();
    let input = s.fixture("test.frm", "../image-fallout/tests/fixtures/aliased-tail.frm.hex");
    let dir = s.0.join("export");
    success(&["export", text(&input), text(&dir), "--json"]);
    let before = fs::read(dir.join("manifest.json")).unwrap();
    let out = cli(&["export", text(&input), text(&dir), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read(dir.join("manifest.json")).unwrap(), before);
    let mut manifest: Value = serde_json::from_slice(&before).unwrap();
    manifest["sequences"][0]["id"] = "../../escape".into();
    fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    let output = s.0.join("out.frm");
    let out = cli(&["import", text(&dir), "frm", text(&output), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!output.exists());
}

#[test]
fn exports_declared_set_from_override_and_imports_members() {
    let s = Scratch::new();
    let key = s.fixture("chitin.key", "tests/fixtures/empty.key.hex");
    assert!(key.exists());
    let bam = s.fixture("test.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let overrides = s.0.join("override");
    fs::create_dir(&overrides).unwrap();
    fs::write(overrides.join("ANIMATE.IDS"), b"0xF123 TEST\n").unwrap();
    fs::write(
        overrides.join("F123.INI"),
        b"[general]\nanimation_type=F000\n[monster_icewind]\nresref=TEST\n",
    )
    .unwrap();
    for suffix in [
        "G1", "G2", "G11", "G12", "G13", "G14", "G15", "G21", "G22", "G23", "G24", "G25",
    ] {
        fs::copy(&bam, overrides.join(format!("TEST{suffix}.BAM"))).unwrap();
    }
    let output = s.0.join("set");
    let info = success(&["export-set", text(&s.0), "bgee", "F123", text(&output), "--json"]);
    assert!(info["members"].as_u64().unwrap() > 0);
    let manifest: Value = serde_json::from_slice(&fs::read(output.join("set.json")).unwrap()).unwrap();
    assert_eq!(manifest["kind"], "bgforge-animation-set");
    assert_eq!(manifest["source"]["id"].as_f64(), Some(61731.0));
    let restored = s.0.join("restored");
    let info = success(&["import", text(&output), "bam", text(&restored), "--json"]);
    assert_eq!(
        info["files"].as_array().unwrap().len(),
        manifest["members"].as_array().unwrap().len()
    );
}

#[test]
fn ie_install_every_bam_interchange_roundtrip() {
    let Some(game) = std::env::var_os("BGFORGE_IE_GAME") else {
        eprintln!("SKIP IE install round trips: BGFORGE_IE_GAME is unset");
        return;
    };
    let s = Scratch::new();
    let session = session_ie::Session::open(Path::new(&game)).unwrap();
    let names = session.list("bam").unwrap();
    assert!(!names.is_empty());
    let mut passed = 0;
    let mut failures = Vec::new();
    for name in &names {
        let bytes = session.read(name, "bam").unwrap();
        let input = s.0.join("input.bam");
        fs::write(&input, &bytes).unwrap();
        if bytes.starts_with(b"BAM V2  ") {
            let bam = image_ie::bam_v2::BamV2::open(bytes.clone()).unwrap();
            for page in bam.required_pages(None) {
                let resref = format!("MOS{page:04}");
                fs::write(
                    s.0.join(format!("{resref}.PVRZ")),
                    session.read(&resref, "pvrz").unwrap(),
                )
                .unwrap();
            }
        }
        let directory = s.0.join("export");
        let out = cli(&["export", text(&input), text(&directory), "--json"]);
        if !out.status.success() {
            failures.push(format!("{name}: export: {}", String::from_utf8_lossy(&out.stderr)));
            continue;
        }
        let output = s.0.join("output.bam");
        let format = if bytes.starts_with(b"BAM V2  ") {
            "bamv2"
        } else if bytes.starts_with(b"BAMC") {
            "bamc"
        } else {
            "bam"
        };
        // The output subdirectory keeps new texture pages separate from source pages.
        let target = s.0.join("target");
        fs::create_dir(&target).unwrap();
        let output = target.join(output.file_name().unwrap());
        let out = cli(&["import", text(&directory), format, text(&output), "--json"]);
        if out.status.success() {
            if format == "bamv2" {
                let a = member_at(&input);
                let b = member_at(&output);
                let contents = |a: &image_core::Animation| {
                    a.sequences
                        .iter()
                        .map(|refs| refs.iter().map(|&i| a.frames[i].clone()).collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                };
                if contents(&a) == contents(&b) {
                    passed += 1;
                } else {
                    failures.push(format!("{name}: RGBA content changed after BC3 recompression"));
                }
            } else {
                let source = image_ie::bam::Bam::open(bytes).unwrap();
                let a = source.animation().unwrap();
                let target = image_ie::bam::Bam::open(fs::read(&output).unwrap()).unwrap();
                let b = target.animation().unwrap();
                let contents = |a: &image_core::Animation| {
                    a.sequences
                        .iter()
                        .map(|refs| refs.iter().map(|&i| a.frames[i].clone()).collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                };
                if contents(&a) == contents(&b) && a.palette == b.palette && source.transparent == target.transparent {
                    passed += 1;
                } else {
                    failures.push(format!("{name}: animation content changed"));
                }
            }
        } else {
            failures.push(format!("{name}: import: {}", String::from_utf8_lossy(&out.stderr)));
        }
        fs::remove_dir_all(directory).unwrap();
        fs::remove_dir_all(target).unwrap();
    }
    eprintln!(
        "IE BAM round trips: {passed}/{}; failures: {}",
        names.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn member_at(path: &Path) -> image_core::Animation {
    let bytes = fs::read(path).unwrap();
    let mut pages = std::collections::BTreeMap::new();
    if bytes.starts_with(b"BAM V2  ") {
        for page in image_ie::bam_v2::BamV2::open(bytes.clone())
            .unwrap()
            .required_pages(None)
        {
            let name = format!("MOS{page:04}.PVRZ");
            pages.insert(name.clone(), fs::read(path.parent().unwrap().join(name)).unwrap());
        }
    }
    image_ie::animation_document::MemberDocument::open(bytes, &pages)
        .unwrap()
        .animation()
        .unwrap()
}
