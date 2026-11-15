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
    let bank = s.0.join("bank");
    let report = success(&["import", text(&dir), "fr0-fr5", text(&bank), "--json"]);
    assert_eq!(report["files"].as_array().unwrap().len(), 6);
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
    assert_eq!(info["palette"], Value::Null);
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
    let outside = s.0.join("outside");
    fs::create_dir(&outside).unwrap();
    for entry in fs::read_dir(dir.join("NE")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), outside.join(entry.file_name())).unwrap();
    }
    manifest["frameTable"][0]["png"] = "../outside/000.png".into();
    fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    let output = s.0.join("out.frm");
    let out = cli(&["import", text(&dir), "frm", text(&output), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("missing referenced PNG"));
    assert!(!output.exists());
}

#[test]
fn shared_set_members_write_once_and_conflicting_variants_fail() {
    let s = Scratch::new();
    let input = s.fixture("test.frm", "../image-fallout/tests/fixtures/aliased-tail.frm.hex");
    let set = s.0.join("set");
    fs::create_dir(&set).unwrap();
    let member = set.join("member");
    success(&["export", text(&input), text(&member), "--json"]);
    let mut manifest = serde_json::json!({"manifestVersion":1,"kind":"bgforge-animation-set","source":{"id":1,"title":"sprite"},"members":[{"resref":"SPRITE","armour":1,"directory":"member"},{"resref":"SPRITE","armour":2,"directory":"member"}]});
    fs::write(set.join("set.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    let output = s.0.join("merged");
    let info = success(&["import", text(&set), "bam", text(&output), "--json"]);
    assert_eq!(info["files"].as_array().unwrap().len(), 1);
    let other = set.join("other");
    success(&["export", text(&input), text(&other), "--json"]);
    let mut changed: Value = serde_json::from_slice(&fs::read(other.join("manifest.json")).unwrap()).unwrap();
    let x = changed["frameTable"][0]["offsets"][0].as_i64().unwrap();
    changed["frameTable"][0]["offsets"][0] = x.checked_add(1).unwrap().into();
    fs::write(other.join("manifest.json"), serde_json::to_vec(&changed).unwrap()).unwrap();
    manifest["members"][1]["directory"] = "other".into();
    fs::write(set.join("set.json"), serde_json::to_vec(&manifest).unwrap()).unwrap();
    let refused = s.0.join("refused");
    let out = cli(&["import", text(&set), "bam", text(&refused), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("conflicting set members: SPRITE.bam"));
    assert!(!refused.exists());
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
    let inspected = success(&["validate", text(&output), "--json"]);
    assert_eq!(inspected["format"], "set");
    let restored = s.0.join("restored");
    let info = success(&["import", text(&output), "bam", text(&restored), "--json"]);
    assert_eq!(
        info["files"].as_array().unwrap().len(),
        manifest["members"].as_array().unwrap().len()
    );
}

#[test]
fn game_export_resolves_bam_v2_pages_through_the_ie_namespace() {
    let s = Scratch::new();
    s.fixture("chitin.key", "tests/fixtures/empty.key.hex");
    let png = s.fixture("rgba.png", "../image-core/tests/fixtures/rgba-stored.png.hex");
    let decoded = image_core::png::Png::open(fs::read(png).unwrap())
        .unwrap()
        .decode()
        .unwrap();
    let animation = image_core::Animation {
        model: image_core::ColourModel::Rgba,
        palette: None,
        frames: vec![decoded.frame],
        sequences: vec![vec![0]],
        ..image_core::Animation::default()
    };
    let encoded = image_ie::bam_v2::encode(
        &animation,
        image_ie::bam_v2::WriteOptions {
            base_page: Some(4200),
            source_blocks: None,
            retained_frames: None,
        },
    )
    .unwrap();
    let overrides = s.0.join("override");
    fs::create_dir(&overrides).unwrap();
    let input = overrides.join("SPRITE.BAM");
    fs::write(&input, encoded.bam).unwrap();
    for (page, bytes) in encoded.pages {
        fs::write(overrides.join(format!("MOS{page:04}.PVRZ")), bytes).unwrap();
    }
    let direct = s.0.join("direct");
    let game = s.0.join("game-export");
    success(&["export", text(&input), text(&direct), "--json"]);
    success(&["export", "SPRITE.BAM", text(&game), "--game", text(&s.0), "--json"]);
    for name in ["manifest.json", "00/000.png"] {
        assert_eq!(fs::read(direct.join(name)).unwrap(), fs::read(game.join(name)).unwrap());
    }
    let inventory = success(&["inspect", "--game", text(&s.0), "--json"]);
    assert_eq!(inventory["family"], "ie");
    assert_eq!(inventory["resources"], serde_json::json!(["SPRITE.BAM"]));
}

#[test]
fn closed_output_pipes_preserve_exit_status_and_exports() {
    let s = Scratch::new();
    let input = s.fixture("test.frm", "../image-fallout/tests/fixtures/aliased-tail.frm.hex");
    let output = s.0.join("export");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_fgimg"))
        .args(["export", text(&input), text(&output), "--json"])
        .stdout(writer)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(output.join("manifest.json").is_file());
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_fgimg"))
        .arg("unknown")
        .stderr(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
}

#[test]
fn validation_reports_diagnostics_as_json_and_fails() {
    let s = Scratch::new();
    let input = s.0.join("short.pal");
    fs::write(&input, [0]).unwrap();
    let out = cli(&["validate", text(&input), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let info: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(info["diagnostics"][0]["code"], "truncated-palette");
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "fgimg: validation failed\n");
}

#[test]
fn conversion_refuses_a_texture_page_as_the_bam_output_name() {
    let s = Scratch::new();
    let input = s.fixture("test.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let output = s.0.join("MOS0000.PVRZ");
    let out = cli(&["convert", text(&input), "bamv2", text(&output), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("conflicts with texture page"));
    assert!(!output.exists());
}

#[test]
fn conversion_refuses_nonzero_transparency_for_frm() {
    let s = Scratch::new();
    let input = s.fixture("test.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let mut animation = image_ie::bam::Bam::open(fs::read(&input).unwrap())
        .unwrap()
        .animation()
        .unwrap();
    animation.palette = image_fallout::pal::Pal::open(image_fallout::pal::DEFAULT_BYTES.to_vec(), false)
        .unwrap()
        .palette()
        .copied();
    animation.sequences = vec![vec![0]];
    animation.frames[0].pixels.fill(7);
    fs::write(
        &input,
        image_ie::bam::encode(&animation, 7, &vec![false; animation.frames.len()]).unwrap(),
    )
    .unwrap();
    let output = s.0.join("output.frm");
    let out = cli(&["convert", text(&input), "frm", text(&output), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("transparency at index zero"));
    assert!(!output.exists());
}

#[test]
fn fallout_install_loose_frm_interchange_roundtrip() {
    let Some(game) = std::env::var_os("BGFORGE_FALLOUT_GAME") else {
        eprintln!(
            "SKIP Fallout loose-file round trips: BGFORGE_FALLOUT_GAME is unset; DAT access needs a native archive API"
        );
        return;
    };
    fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                collect(&entry.path(), files);
            } else if entry.path().extension().is_some_and(|e| {
                matches!(
                    e.to_string_lossy().to_ascii_lowercase().as_str(),
                    "frm" | "fr0" | "fr1" | "fr2" | "fr3" | "fr4" | "fr5"
                )
            }) {
                files.push(entry.path());
            }
        }
    }
    let s = Scratch::new();
    let mut inputs = Vec::new();
    collect(&PathBuf::from(game).join("data"), &mut inputs);
    assert!(!inputs.is_empty());
    for (index, input) in inputs.iter().enumerate() {
        let directory = s.0.join(format!("export-{index}"));
        success(&["export", text(input), text(&directory), "--json"]);
        let output = s.0.join(format!("output-{index}.frm"));
        success(&["import", text(&directory), "frm", text(&output), "--json"]);
        let a = image_fallout::frm::Frm::open(fs::read(input).unwrap())
            .unwrap()
            .animation()
            .unwrap();
        let b = image_fallout::frm::Frm::open(fs::read(&output).unwrap())
            .unwrap()
            .animation()
            .unwrap();
        let content = |a: &image_core::Animation| {
            a.sequences
                .iter()
                .map(|refs| refs.iter().map(|&i| a.frames[i].clone()).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        };
        assert_eq!(content(&a), content(&b), "{}", input.display());
        assert_eq!(
            (a.fps, a.action_frame, a.direction_x, a.direction_y),
            (b.fps, b.action_frame, b.direction_x, b.direction_y)
        );
    }
    eprintln!(
        "Fallout loose FRM round trips: {}/{}; DAT resources were not enumerated",
        inputs.len(),
        inputs.len()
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
    let mut names = session.list("bam").unwrap();
    if let Ok(name) = std::env::var("BGFORGE_IE_BAM_FILTER") {
        names.retain(|candidate| candidate.eq_ignore_ascii_case(&name));
    }
    assert!(!names.is_empty());
    let mut passed = 0;
    let mut failures = Vec::new();
    let mut version_two = 0;
    let mut added_tables = 0;
    let mut moved_to_version_two = 0;
    eprintln!("IE BAM inventory: {} resources", names.len());
    for (index, name) in names.iter().enumerate() {
        if index.is_multiple_of(100) {
            eprintln!(
                "IE BAM progress: {index}/{}; passed={passed}; failures={}",
                names.len(),
                failures.len()
            );
        }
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
            if directory.exists() {
                fs::remove_dir_all(&directory).unwrap();
            }
            continue;
        }
        let a = member_at(&input);
        let manifest: Value = serde_json::from_slice(&fs::read(directory.join("manifest.json")).unwrap()).unwrap();
        if manifest["manifestVersion"] == 2 {
            version_two += 1;
        }
        let previously_needed_table = a.sequences.iter().flatten().any(|&r| r >= a.frames.len())
            || a.frames.iter().any(|f| f.width == 0 || f.height == 0);
        if manifest["frameTable"].is_array() && !previously_needed_table {
            added_tables += 1;
            let previously_stored_palette = a.model == image_core::ColourModel::Indexed
                && a.palette.is_some()
                && a.sequences.iter().all(Vec::is_empty);
            if manifest["transparentAlpha"].is_null() && !previously_stored_palette {
                moved_to_version_two += 1;
            }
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
        if format == "bamv2" {
            fs::write(&output, &bytes).unwrap();
            for page in image_ie::bam_v2::BamV2::open(bytes.clone())
                .unwrap()
                .required_pages(None)
            {
                let name = format!("MOS{page:04}.PVRZ");
                fs::copy(s.0.join(&name), target.join(name)).unwrap();
            }
        }
        let out = cli(&["import", text(&directory), format, text(&output), "--json"]);
        if out.status.success() {
            if format == "bamv2" {
                let b = member_at(&output);
                if a.frames == b.frames && a.sequences == b.sequences {
                    passed += 1;
                } else {
                    failures.push(format!(
                        "{name}: RGBA frame table or cycle entries changed after import over the original"
                    ));
                }
            } else {
                let source = image_ie::bam::Bam::open(bytes).unwrap();
                let target = image_ie::bam::Bam::open(fs::read(&output).unwrap()).unwrap();
                let b = target.animation().unwrap();
                if a.frames == b.frames
                    && a.sequences == b.sequences
                    && a.palette == b.palette
                    && source.transparent == target.transparent
                {
                    passed += 1;
                } else {
                    failures.push(format!(
                        "{name}: frame table or cycle entries changed ({} -> {} frames)",
                        a.frames.len(),
                        b.frames.len()
                    ));
                }
            }
        } else {
            failures.push(format!("{name}: import: {}", String::from_utf8_lossy(&out.stderr)));
        }
        fs::remove_dir_all(directory).unwrap();
        fs::remove_dir_all(target).unwrap();
    }
    eprintln!(
        "IE BAM manifests: v2={version_two}; newly required tables={added_tables}; v1 to v2={moved_to_version_two}"
    );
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

#[test]
fn import_over_original_v2_retains_pages_and_encodes_only_changed_frames() {
    let s = Scratch::new();
    let frame = image_core::Frame {
        width: 4,
        height: 4,
        offset_x: 1,
        offset_y: -2,
        pixels: (0_u8..64).map(|value| value.saturating_mul(3)).collect(),
    };
    let animation = image_core::Animation {
        model: image_core::ColourModel::Rgba,
        palette: None,
        frames: vec![frame.clone(), frame],
        sequences: vec![vec![0, 1]],
        ..Default::default()
    };
    let encoded = image_ie::bam_v2::encode(
        &animation,
        image_ie::bam_v2::WriteOptions {
            base_page: Some(7),
            ..Default::default()
        },
    )
    .unwrap();
    let original = encoded.bam.clone();
    let input = s.0.join("image.bam");
    fs::write(&input, &encoded.bam).unwrap();
    for (page, bytes) in &encoded.pages {
        fs::write(s.0.join(format!("MOS{page:04}.PVRZ")), bytes).unwrap();
    }
    let directory = s.0.join("directory");
    success(&["export", text(&input), text(&directory), "--json"]);
    let result = success(&["import", text(&directory), "bamv2", text(&input), "--json"]);
    assert_eq!(result["losses"], serde_json::json!([]));
    assert_eq!(fs::read(&input).unwrap(), original);
    assert_eq!(fs::read(s.0.join("MOS0007.PVRZ")).unwrap(), encoded.pages[&7]);
    let path = directory.join("00/001.png");
    let mut decoded = image_core::png::Png::open(fs::read(&path).unwrap())
        .unwrap()
        .decode()
        .unwrap();
    decoded.frame.pixels.fill(255);
    fs::write(
        path,
        image_core::png::encode(&decoded.frame, decoded.model, decoded.palette.as_ref()).unwrap(),
    )
    .unwrap();
    let changed = success(&["import", text(&directory), "bamv2", text(&input), "--json"]);
    assert_eq!(changed["losses"], serde_json::json!(["BC3 texture compression"]));
    let new = image_ie::bam_v2::BamV2::open(fs::read(&input).unwrap()).unwrap();
    let old = image_ie::bam_v2::BamV2::open(original).unwrap();
    assert_eq!(new.frame_blocks(&new.frames[0]), old.frame_blocks(&old.frames[0]));
    assert_eq!(fs::read(s.0.join("MOS0007.PVRZ")).unwrap(), encoded.pages[&7]);
    assert!(s.0.join("MOS0008.PVRZ").is_file());
    let fresh = s.0.join("fresh");
    fs::create_dir(&fresh).unwrap();
    let result = success(&[
        "import",
        text(&directory),
        "bamv2",
        text(&fresh.join("image.bam")),
        "--json",
    ]);
    assert_eq!(result["losses"], serde_json::json!(["BC3 texture compression"]));
}

#[test]
fn animation_probe_lists_resources_and_checks_existence() {
    let s = Scratch::new();
    s.fixture("chitin.key", "tests/fixtures/empty.key.hex");
    fs::create_dir(s.0.join("override")).unwrap();
    let bam = s.fixture("source.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    fs::copy(bam, s.0.join("override/TEST.BAM")).unwrap();
    let files = success(&["probe", text(&s.0), "bgee", "files", "TE", "--json"]);
    assert_eq!(files["files"], serde_json::json!(["TEST"]));
    let exists = success(&["probe", text(&s.0), "bgee", "exists", "TEST", "MISSING", "--json"]);
    assert_eq!(exists["TEST"], true);
    assert_eq!(exists["MISSING"], false);
}

#[test]
fn native_benchmark_reports_codec_ratios() {
    let s = Scratch::new();
    let input = s.fixture("source.bam", "../image-ie/tests/fixtures/raw-rle.bam.hex");
    let result = success(&["bench", "3", text(&input), "--json"]);
    assert!(result[0]["oneFrameRatio"].as_f64().unwrap() >= 0.0);
    assert!(result[0]["tablesRatio"].as_f64().unwrap() >= 0.0);
}
