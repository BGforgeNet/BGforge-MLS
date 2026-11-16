use serde_json::{Value, json};
use transform_core::Service;

fn request(source: &str) -> Value {
    json!({"entry":{"id":"/src/main.td","revision":"buffer","text":source},"modules":[],"resolutions":[],"translation":{"policy":"source"}})
}
#[track_caller]
fn run(service: &mut Service, value: Value) -> Value {
    let request = serde_json::from_value(value).unwrap_or_else(|error| panic!("Invalid request fixture: {error}"));
    serde_json::to_value(service.prepare(request)).unwrap_or_else(|error| panic!("Invalid response: {error}"))
}
#[test]
fn parses_typescript_and_preserves_byte_and_utf16_spans() {
    let mut service = Service::default();
    let source = "const a = '\u{1f600}';\r\nconst b: number = 1;\n";
    let value = run(&mut service, request(source));
    assert_eq!(value["status"], "ready");
    let spans = &value["modules"][0]["statements"];
    assert_eq!(spans[1]["start"]["line"], 1);
    assert_eq!(spans[1]["start"]["column"], 0);
    assert_eq!(spans[0]["end"]["column"], 15);
    assert_eq!(spans[0]["end"]["byte"], 17);
}
#[test]
fn refuses_recovery_and_semantic_syntax_errors_before_returning_modules() {
    for source in ["const = ;", "const a = 1; const a = 2;"] {
        let value = run(&mut Service::default(), request(source));
        assert_eq!(value["status"], "refused", "{value}");
        assert_eq!(value["diagnostics"][0]["file"], "/src/main.td");
        assert!(value["diagnostics"][0]["span"]["start"]["byte"].is_number());
        assert!(value.get("modules").is_none());
    }
}
#[test]
fn returns_import_requests_then_resumes_with_snapshots_and_bounds_cycles() {
    let mut service = Service::default();
    let mut input = request("import { n as value } from './lib'; export default value;");
    let pending = run(&mut service, input.clone());
    assert_eq!(pending["status"], "pending");
    assert_eq!(pending["imports"][0]["specifier"], "./lib");
    assert_eq!(pending["modules"][0]["statements"].as_array().unwrap().len(), 2);
    input["modules"] = json!([{"id":"/src/lib.ts","revision":"1","text":"import './main.td'; export const n = 1;"}]);
    input["resolutions"] = json!([
        {"importer":"/src/main.td","specifier":"./lib","target":"/src/lib.ts"},
        {"importer":"/src/lib.ts","specifier":"./main.td","target":"/src/main.td"}
    ]);
    let ready = run(&mut service, input);
    assert_eq!(ready["status"], "ready", "{ready}");
    assert_eq!(ready["modules"].as_array().unwrap().len(), 2);
}
#[test]
fn missing_import_has_original_identity_and_line() {
    let mut input = request("\nimport './missing';");
    input["resolutions"] = json!([{"importer":"/src/main.td","specifier":"./missing","target":null}]);
    let result = run(&mut Service::default(), input);
    assert_eq!(result["status"], "refused");
    assert_eq!(result["diagnostics"][0]["code"], "missing-module");
    assert_eq!(result["diagnostics"][0]["span"]["start"]["line"], 1);
}
#[test]
fn cache_checks_content_even_when_revision_is_reused_and_entry_overrides_disk() {
    let mut service = Service::default();
    let mut input = request("export const n = 1;");
    input["modules"] = json!([{"id":"/src/main.td","revision":"disk","text":"const = ;"}]);
    assert_eq!(run(&mut service, input)["status"], "ready");
    assert_eq!(run(&mut service, request("const = ;"))["status"], "refused");
}
#[test]
fn repeated_imports_are_one_request_and_type_only_imports_need_no_host() {
    let source = "import type { T } from 'types'; import {a} from 'pkg'; Use(a); export {b} from 'pkg';";
    let result = run(&mut Service::default(), request(source));
    assert_eq!(result["status"], "pending");
    assert_eq!(result["imports"].as_array().unwrap().len(), 1);
    assert_eq!(result["imports"][0]["specifier"], "pkg");
}
#[test]
fn retains_directive_spans_as_statements() {
    let result = run(&mut Service::default(), request("'use strict';\nexport const n = 1;"));
    assert_eq!(result["modules"][0]["statements"].as_array().unwrap().len(), 2);
}
#[test]
fn namespace_aliases_and_reexports_keep_their_authored_ranges() {
    let source = "import Default, * as ns from 'pkg';\nexport {Default as alias}; export {a as b} from './other.tbaf';";
    let result = run(&mut Service::default(), request(source));
    assert_eq!(result["status"], "pending");
    assert_eq!(result["imports"][0]["specifier"], "pkg");
    assert_eq!(result["imports"][1]["specifier"], "./other.tbaf");
    assert_eq!(result["imports"][1]["span"]["start"]["line"], 1);
}
#[test]
fn erases_named_type_only_imports_without_requesting_missing_runtime_modules() {
    let value = run(
        &mut Service::default(),
        request("import {type Missing} from 'missing'; export type {Other} from 'other';"),
    );
    assert_eq!(value["status"], "ready", "{value}");
}
#[test]
fn declaration_modules_do_not_load_runtime_dependencies() {
    let mut value = request("import {Engine} from 'engine'; Engine();");
    value["modules"] = json!([{"id":"/types/engine.d.ts","revision":"1","text":"import {Other} from 'other'; export declare const Engine: Other;"}]);
    value["resolutions"] = json!([{"importer":"/src/main.td","specifier":"engine","target":"/types/engine.d.ts"}]);
    let ready = run(&mut Service::default(), value);
    assert_eq!(ready["status"], "ready", "{ready}");
    assert_eq!(ready["modules"].as_array().unwrap().len(), 2);
    assert_eq!(ready["modules"][1]["declarations"], true);
}
#[test]
fn rejects_conflicting_snapshots_instead_of_selecting_an_arbitrary_version() {
    let mut input = request("import './lib';");
    input["modules"] = json!([
        {"id":"/src/lib.ts","revision":"1","text":"export const n=1;"},
        {"id":"/src/lib.ts","revision":"2","text":"export const n=2;"}
    ]);
    let value = run(&mut Service::default(), input);
    assert_eq!(value["status"], "refused");
    assert_eq!(value["diagnostics"][0]["code"], "duplicate-snapshot");
}
#[test]
fn bounds_a_large_graph_without_recursing() {
    let mut input = request("import 'm1';");
    let mut modules = Vec::new();
    let mut resolutions = vec![json!({"importer":"/src/main.td","specifier":"m1","target":"m1"})];
    for index in 1..=1024 {
        let next = index + 1;
        modules.push(json!({"id":format!("m{index}"),"revision":"1","text":format!("import 'm{next}';")}));
        resolutions
            .push(json!({"importer":format!("m{index}"),"specifier":format!("m{next}"),"target":format!("m{next}")}));
    }
    input["modules"] = json!(modules);
    input["resolutions"] = json!(resolutions);
    let value = run(&mut Service::default(), input);
    assert_eq!(value["status"], "refused");
    assert_eq!(value["diagnostics"][0]["code"], "module-limit");
}
#[test]
fn erases_unused_and_inferred_type_imports_but_keeps_side_effect_imports() {
    for source in [
        "import {Missing} from 'missing'; Use(1);",
        "import {Missing} from 'missing'; type T=Missing; Use(1);",
    ] {
        assert_eq!(run(&mut Service::default(), request(source))["status"], "ready");
    }
    assert_eq!(
        run(&mut Service::default(), request("import 'effect';"))["status"],
        "pending"
    );
}
