use serde_json::{Value, json};
use std::collections::BTreeMap;
use transform_core::{Request, Service, TransformResult};

#[test]
fn long_trigger_chains_do_not_consume_helper_recursion_depth() {
    for operator in ["||", "&&"] {
        let condition = (0..256)
            .map(|i| format!("HaveSpell({i})"))
            .collect::<Vec<_>>()
            .join(operator);
        let input = serde_json::from_value(json!({
            "entry":{"id":"/src/main.tbaf","revision":"1","text":format!("function spells() {{ return {condition}; }} if (spells()) {{ Attack(1); }}")},
            "modules":[],"resolutions":[],"translation":{"policy":"source"}
        })).unwrap();
        let result = Service::default().transform_tbaf(input);
        let TransformResult::Success { artifacts, .. } = result else {
            panic!("{result:?}")
        };
        let output = String::from_utf8(artifacts[0].bytes.clone()).unwrap();
        assert_eq!(output.matches("HaveSpell(").count(), 256);
        assert!(output.find("HaveSpell(0)").unwrap() < output.find("HaveSpell(255)").unwrap());
    }
}

#[test]
fn cancellation_bounds_statement_expansion() {
    let request = || {
        serde_json::from_value(json!({"entry":{"id":"/src/main.tbaf","revision":"1","text":"if (True()) { for (let i = 0; i < 1000; i++) { Attack(i); } }"},"modules":[],"resolutions":[],"translation":{"policy":"source"}})).unwrap()
    };
    let cancelled = transform_core::Control::default();
    cancelled.cancel();
    let result = Service::default().transform_tbaf_with_control(request(), &cancelled);
    let TransformResult::Refused { diagnostics } = result else {
        panic!("cancelled expansion continued")
    };
    assert_eq!(diagnostics[0].code, "cancelled");
    let result = Service::default().transform_tbaf_with_control(request(), &transform_core::Control::new(5));
    let TransformResult::Refused { diagnostics } = result else {
        panic!("bounded expansion continued")
    };
    assert_eq!(diagnostics[0].code, "resource-limit");
}

#[test]
fn frozen_tbaf_bytes_refusals_and_origins_match() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let oracle: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("transpilers/test/fixtures/oracle/baseline.json")).unwrap(),
    )
    .unwrap();
    let mut observed = 0;
    for case in oracle["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "tbaf")
    {
        observed += 1;
        let mut input: Request = serde_json::from_value(json!({
            "entry": {"id":case["file"],"revision":"1","text":case["source"]},
            "modules":[], "resolutions":[], "translation":case["options"]["translation"]
        }))
        .unwrap();
        let mut sources = BTreeMap::new();
        for module in case["modules"].as_array().unwrap() {
            sources.insert(
                module["file"].as_str().unwrap().to_owned(),
                module["source"].as_str().unwrap().to_owned(),
            );
        }
        let mut service = Service::default();
        let result = loop {
            let result = service.transform_tbaf(input.clone());
            let TransformResult::Pending { imports } = result else {
                break result;
            };
            for import in imports {
                let parent = std::path::Path::new(&import.importer).parent().unwrap();
                let stem = parent.join(&import.specifier);
                let mut target = None;
                for suffix in [".d.ts", ".ts", "", "/index.ts"] {
                    let id = format!("{}{suffix}", stem.display());
                    let text = sources.get(&id).cloned().or_else(|| {
                        id.strip_prefix("/fixture/")
                            .and_then(|relative| std::fs::read_to_string(root.join(relative)).ok())
                    });
                    if let Some(text) = text {
                        if !input.modules.iter().any(|m| m.id == id) {
                            input.modules.push(transform_core::Snapshot {
                                id: id.clone(),
                                revision: "1".into(),
                                text,
                            });
                        }
                        target = Some(id);
                        break;
                    }
                }
                input.resolutions.push(transform_core::Resolution {
                    importer: import.importer,
                    specifier: import.specifier,
                    target,
                });
            }
        };
        let expected = &case["result"];
        match result {
            TransformResult::Success {
                artifacts,
                warnings,
                provenance,
            } => {
                assert_eq!(expected["status"], "success", "{}: {:?}", case["source"], expected);
                assert_eq!(
                    String::from_utf8(artifacts[0].bytes.clone()).unwrap(),
                    expected["output"].as_str().unwrap(),
                    "{}",
                    case["source"]
                );
                assert!(warnings.is_empty());
                let map: Vec<_> = provenance
                    .iter()
                    .map(|origin| {
                        origin
                            .source
                            .as_ref()
                            .map(|source| json!({"file":source.file,"line":source.span.start.line}))
                    })
                    .collect();
                assert_eq!(json!(map), expected["sourceMap"], "origins: {}", case["source"]);
            }
            TransformResult::Refused { diagnostics } => {
                assert_eq!(expected["status"], "refused", "{}: {:?}", case["source"], diagnostics);
                assert_eq!(diagnostics[0].message, expected["message"], "{}", case["source"]);
                assert_eq!(diagnostics[0].file, expected["location"]["file"]);
                assert_eq!(
                    diagnostics[0].span.start.line + 1,
                    expected["location"]["line"].as_u64().unwrap() as u32,
                    "{}",
                    case["source"]
                );
            }
            TransformResult::Pending { .. } => unreachable!("the host resolved each pending import"),
        }
    }
    assert_eq!(observed, 60);
}
