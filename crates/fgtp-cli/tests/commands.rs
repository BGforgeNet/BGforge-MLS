#![expect(
    clippy::unwrap_used,
    reason = "Test setup and assertions fail immediately on invalid fixtures or command output"
)]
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
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp");
        let path = root.join(format!(
            "S5A-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn source(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, source).unwrap();
        path
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_fgtp"))
            .current_dir(&self.0)
            .env("PATH", "")
            .args(args)
            .output()
            .unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
const TD: &str = "function hello() { say(tra(1)); exit(); }\nexport default begin(\"HELLO\", [hello]);\n";
const TBAF: &str = "if (See(Player1)) { Attack(Player1); }\n";

#[test]
fn repository_samples_match_the_committed_output_bytes_without_node() {
    let s = Scratch::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../server/test");
    for (language, source_extension, output_extension, expected_count) in
        [("td", "td", "d", 11), ("tbaf", "tbaf", "baf", 16)]
    {
        let mut sources = fs::read_dir(root.join(language).join("samples"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == source_extension))
            .collect::<Vec<_>>();
        sources.sort();
        assert_eq!(sources.len(), expected_count);
        for source in sources {
            let expected = root
                .join(language)
                .join("samples-expected")
                .join(source.file_name().unwrap())
                .with_extension(output_extension);
            let out = s.run(&[source.to_str().unwrap()]);
            assert!(
                out.status.success(),
                "{}: {}",
                source.display(),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, fs::read(expected).unwrap(), "{}", source.display());
        }
    }
}

#[test]
fn help_states_the_typecheck_contract_and_unknown_flags_fail() {
    let s = Scratch::new();
    let out = s.run(&["--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("TypeScript type check"));
    assert_eq!(s.run(&["--chekc"]).status.code(), Some(1));
}
#[test]
fn native_checks_core_rules_without_the_typescript_typecheck() {
    let s = Scratch::new();
    s.source(
        "hello.td",
        "const ID: string = 4;\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n",
    );
    let out = s.run(&["hello.td"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8(out.stdout).unwrap().contains("SAY @4"));
    s.source(
        "hello.td",
        "function hello() { say(4); exit(); }\nexport default begin('HELLO', [hello]);\n",
    );
    let out = s.run(&["hello.td", "--no-typecheck"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains("dialog text"));
}
#[cfg(unix)]
#[test]
fn symlink_entry_keeps_its_name_and_resolves_imports_from_the_real_directory() {
    let s = Scratch::new();
    let source = s.source("real/hello.td", "import { ID } from './value';\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    s.source("real/value.ts", "export const ID = 6;");
    std::os::unix::fs::symlink(source, s.0.join("alias.td")).unwrap();
    let out = s.run(&["alias.td"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Generated from alias.td"));
    assert!(text.contains("SAY @6"));
}
#[test]
fn stdout_transpiles_without_node_game_or_weidu() {
    let s = Scratch::new();
    s.source("hello.td", TD);
    let out = s.run(&["hello.td"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("BEGIN HELLO\n"));
    assert!(text.contains("SAY @1"));
    assert!(!s.0.join("hello.d").exists());
}
#[test]
fn save_check_and_uppercase_extensions_preserve_input() {
    let s = Scratch::new();
    s.source("hello.TD", TD);
    assert_eq!(s.run(&["hello.TD", "--check"]).status.code(), Some(1));
    assert!(s.run(&["hello.TD", "--save"]).status.success());
    assert!(s.0.join("hello.d").is_file());
    assert_eq!(fs::read_to_string(s.0.join("hello.TD")).unwrap(), TD);
    assert!(s.run(&["hello.TD", "--check"]).status.success());
    assert_eq!(s.run(&["hello.TD", "--save", "--check"]).status.code(), Some(1));
}
#[test]
fn recursive_mode_finds_both_languages_and_applies_exclusions() {
    let s = Scratch::new();
    s.source("a.td", TD);
    s.source("nested/b.tbaf", TBAF);
    s.source("skip.td", "bad syntax {");
    s.source("exclude.txt", "# skip\nnested/../skip.td\nmissing.td\n");
    assert_eq!(s.run(&["."]).status.code(), Some(1));
    let out = s.run(&[
        ".",
        "-r",
        "--save",
        "--exclude-from",
        "exclude.txt",
        "--jobs",
        "2",
        "-q",
    ]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(s.0.join("a.d").exists());
    assert!(s.0.join("nested/b.baf").exists());
    assert!(!s.0.join("skip.d").exists());
    assert!(!String::from_utf8(out.stdout).unwrap().contains("Summary"));
}
#[test]
fn imported_snapshots_and_package_exports_compile() {
    let s = Scratch::new();
    s.source("hello.td", "import { TEXT } from './text';\nimport { ID } from 'constants';\nfunction hello() { say(tra(TEXT + ID)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    s.source("text.ts", "export const TEXT = 2;");
    s.source(
        "node_modules/constants/package.json",
        r#"{"exports":{".":{"node":"./wrong.ts","import":"./value.ts","default":"./bad.ts"}}}"#,
    );
    s.source("node_modules/constants/value.ts", "export const ID = 3;");
    s.source("node_modules/constants/wrong.ts", "export const ID = 99;");
    let out = s.run(&["hello.td"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8(out.stdout).unwrap().contains("SAY @5"));
}
#[test]
fn package_patterns_use_the_most_specific_match_and_neutral_main_fields() {
    let s = Scratch::new();
    s.source("hello.td", "import { ID } from 'values/specific/id';\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    s.source(
        "node_modules/values/package.json",
        r#"{"exports":{"./*":"./wrong.ts","./specific/*":"./value.ts"}}"#,
    );
    s.source("node_modules/values/value.ts", "export const ID = 4;");
    s.source("node_modules/values/wrong.ts", "export const ID = 99;");
    let out = s.run(&["hello.td"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8(out.stdout).unwrap().contains("SAY @4"));
    s.source("hello.td", "import { ID } from 'values';\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    s.source(
        "node_modules/values/package.json",
        r#"{"main":"./value.ts","module":"./value.ts"}"#,
    );
    let out = s.run(&["hello.td"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("Cannot resolve import 'values'")
    );
    s.source("hello.td", "import { ID } from 'values/private';\nfunction hello() { say(tra(ID)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    s.source("node_modules/values/package.json", r#"{"exports":"./value.ts"}"#);
    let out = s.run(&["hello.td"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("Cannot resolve import 'values/private'")
    );
}
#[test]
fn missing_import_and_semantic_refusal_keep_source_locations() {
    let s = Scratch::new();
    s.source("hello.td", "import { TEXT } from './missing';\nfunction hello() { say(tra(TEXT)); exit(); }\nexport default begin('HELLO', [hello]);\n");
    let out = s.run(&["hello.td"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("Cannot resolve import './missing'"));
    assert!(text.contains("hello.td:1"));
    s.source(
        "hello.td",
        "export default begin('HELLO', []);\n\nalterTrans('HELLO', 1);\n",
    );
    let out = s.run(&["hello.td"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains("hello.td:3"));
}
#[test]
fn output_write_failure_is_an_error_and_leaves_source_intact() {
    let s = Scratch::new();
    s.source("hello.td", TD);
    fs::create_dir(s.0.join("hello.d")).unwrap();
    let out = s.run(&["hello.td", "--save"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!out.stderr.is_empty());
    assert_eq!(fs::read_to_string(s.0.join("hello.td")).unwrap(), TD);
}
#[test]
fn closed_pipes_preserve_status_and_complete_saved_outputs() {
    let s = Scratch::new();
    s.source("a.td", TD);
    s.source("b.tbaf", TBAF);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_fgtp"))
        .current_dir(&s.0)
        .args([".", "-r", "--save"])
        .stdout(writer)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(s.0.join("a.d").exists());
    assert!(s.0.join("b.baf").exists());
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_fgtp"))
        .arg("--bad")
        .stderr(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
}
#[cfg(unix)]
#[test]
fn readonly_outputs_and_full_output_stream_fail() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scratch::new();
    s.source("hello.td", TD);
    let output = s.source("hello.d", "stale");
    fs::set_permissions(&output, fs::Permissions::from_mode(0o444)).unwrap();
    let out = s.run(&["hello.td", "--save"]);
    fs::set_permissions(&output, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(out.status.code(), Some(1));
    if Path::new("/dev/full").exists() {
        let status = Command::new(env!("CARGO_BIN_EXE_fgtp"))
            .current_dir(&s.0)
            .arg("hello.td")
            .stdout(fs::File::create("/dev/full").unwrap())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(1));
    }
}

#[test]
fn dotted_module_basenames_append_source_suffixes_and_prefer_declarations() {
    let s = Scratch::new();
    s.source("lib.part.ts", "export const ID = 4;");
    s.source("engine.ids.d.ts", "export declare function See(): boolean;");
    s.source("engine.ids.ts", "export function See(){return false;}");
    s.source("actions.d.ts", "export declare function Probe(n: number): void;");
    s.source(
        "main.td",
        "import {ID} from './lib.part'; function s(){say(tra(ID));exit();} begin('D',[s]);",
    );
    s.source("main.tbaf", "import {ID} from './lib.part'; import {See} from './engine.ids'; import {Probe} from './actions.d'; if(See()){Probe(ID);}");
    for (entry, expected) in [("main.td", "SAY @4"), ("main.tbaf", "Probe(4)")] {
        let result = s.run(&[entry]);
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        assert!(String::from_utf8(result.stdout).unwrap().contains(expected));
    }
}
