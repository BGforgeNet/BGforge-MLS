use serde_json::json;
use transform_core::{Request, Service, TransformResult};

#[test]
fn state_numbers_exclude_non_integers_and_preserve_numeric_order() {
    use transform_core::dialog::StateNumber;
    assert!(StateNumber::new(f64::NAN).is_none());
    assert!(StateNumber::new(f64::INFINITY).is_none());
    assert!(StateNumber::new(1.5).is_none());
    assert_eq!(StateNumber::new(-0.0), StateNumber::new(0.0));
    let mut values = [
        StateNumber::new(1e30).unwrap(),
        16.into(),
        StateNumber::new(2147483648.0).unwrap(),
    ];
    values.sort();
    assert_eq!(values.map(|value| value.to_string()), ["16", "2147483648", "1e+30"]);
}

#[test]
fn cancellation_and_budget_refuse_td_expansion_without_artifacts() {
    let request = || {
        serde_json::from_value(json!({
        "entry": {"id":"/src/main.td", "revision":"1", "text":"function start() {say(tra(1)); for(let i=0;i<1000;i++){reply(tra(i)).exit();}} begin(\"DLG\",[start]);"},
        "modules":[], "resolutions":[], "translation":{"policy":"source"}
    })).unwrap()
    };
    let cancelled = transform_core::Control::default();
    cancelled.cancel();
    let TransformResult::Refused { diagnostics } = Service::default().transform_td_with_control(request(), &cancelled)
    else {
        panic!("cancelled expansion continued")
    };
    assert_eq!(diagnostics[0].code, "cancelled");
    let TransformResult::Refused { diagnostics } =
        Service::default().transform_td_with_control(request(), &transform_core::Control::new(5))
    else {
        panic!("bounded expansion continued")
    };
    assert_eq!(diagnostics[0].code, "resource-limit");
}
#[test]
fn td_builds_dialog_states_and_discovers_targets() {
    let input:Request=serde_json::from_value(json!({"entry":{"id":"/src/main.td","revision":"buffer","text":"function start() { say(tra(1)); reply(tra(2)).goTo(end); }\nfunction end() {say(\"done\"); exit();}\nbegin(\"DLG\",[start]);"},"modules":[],"resolutions":[],"translation":{"policy":"source"}})).unwrap();
    let result = Service::default().transform_td(input);
    let TransformResult::Success {
        artifacts,
        provenance,
        warnings,
    } = result
    else {
        panic!("{result:?}")
    };
    assert_eq!(
        String::from_utf8(artifacts[0].bytes.clone()).unwrap(),
        "/* Generated from main.td - do not edit */\n\nBEGIN DLG\n\nIF ~~ start\n    SAY @1\n    ++ @2 + end\nEND\n\nIF ~~ end\n    SAY ~done~\n    IF ~~ EXIT\nEND\n"
    );
    assert!(warnings.is_empty());
    assert_eq!(provenance[4].source.as_ref().unwrap().span.start.line, 0);
    assert_eq!(provenance[9].source.as_ref().unwrap().span.start.line, 1);
}
