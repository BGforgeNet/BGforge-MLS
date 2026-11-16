use serde_json::{Value as Json, json};
use transform_core::{Snapshot, evaluate};

fn source(text: &str) -> Snapshot {
    Snapshot {
        id: "/src/value.td".into(),
        revision: "1".into(),
        text: text.into(),
    }
}

#[test]
fn folds_values_with_lazy_lexical_bindings_and_literal_spelling() {
    for (text, expected) in [
        (
            "const result = later + 1; const later = 4;",
            json!({"kind":"int","value":5}),
        ),
        (
            "const result = 0xFFFFFFFF;",
            json!({"kind":"int","value":-1,"text":"0xFFFFFFFF"}),
        ),
        (
            "const result = -2147483648;",
            json!({"kind":"int","value":-2147483648_i64}),
        ),
        ("const result = `n${1_000}`;", json!({"kind":"string","value":"n1000"})),
        (
            "const a = [1, 2]; const result = [...a, 3][2];",
            json!({"kind":"int","value":3}),
        ),
        (
            "const a = {n: 4}; const result = {...a, n: 7}.n;",
            json!({"kind":"int","value":7}),
        ),
        ("const result = '\u{1f600}'.length;", json!({"kind":"int","value":2})),
        (
            "const result = true || missing + 1;",
            json!({"kind":"bool","value":true}),
        ),
        ("const result = obj('[PC]');", json!({"kind":"object","spec":"[PC]"})),
        (
            "const result = tra(12);",
            json!({"kind":"strref","ref":{"form":"tra","id":12}}),
        ),
    ] {
        let value = evaluate(&source(text), "result").unwrap();
        assert_eq!(serde_json::to_value(value).unwrap(), expected, "{text}");
    }
}

#[test]
fn helpers_close_over_definitions_and_bind_defaults_in_the_callee() {
    let text = "const n = 3; function add(a, b = a + n) { const c = b + 1; return c; }
                function other() { const n = 99; return add(2); } const result = other();";
    assert_eq!(
        serde_json::to_value(evaluate(&source(text), "result").unwrap()).unwrap(),
        json!({"kind":"int","value":6})
    );
}

#[test]
fn arithmetic_uses_checked_int32_and_explicit_quotient_rounding() {
    for (expr, expected) in [
        ("Math.trunc(-7 / 2)", -3),
        ("Math.floor(-7 / 2)", -4),
        ("Math.ceil(-7 / 2)", -3),
        ("1 << 31", i32::MIN),
        ("-1 >>> 1", i32::MAX),
        ("10 / 2", 5),
        ("Math.max(1, 4, 2)", 4),
        ("Math.abs(-5)", 5),
        ("2 ** 5", 32),
    ] {
        let text = format!("const result = {expr};");
        assert_eq!(
            serde_json::to_value(evaluate(&source(&text), "result").unwrap()).unwrap(),
            json!({"kind":"int","value":expected}),
            "{expr}"
        );
    }
}

#[test]
fn refusals_keep_the_authored_expression_and_location() {
    for (text, message) in [
        (
            "const result = other; const other = result;",
            "'result' is defined in terms of itself",
        ),
        ("const result = 2147483648;", "2147483648 does not fit in 32 bits"),
        ("const result = 1 / 0;", "division by zero"),
        (
            "const result = 1.5;",
            "1.5 is not an integer; WeiDU reads integers only",
        ),
        ("const result = undefined;", "'undefined' has no compile-time value"),
        ("const result = true + 1;", "an integer was expected, not a boolean"),
        (
            "const result = [1][2];",
            "index 2 is outside the array, which has 1 elements",
        ),
    ] {
        let error = evaluate(&source(&format!("\r\n{text}")), "result").unwrap_err();
        assert_eq!(error.message, message, "{text}");
        assert_eq!(error.file, "/src/value.td");
        assert_eq!(error.span.start.line, 1);
    }
}

#[test]
fn evaluation_does_not_touch_unused_initializers() {
    let text = "const unused = new Something(); const result = 1;";
    let result: Json = serde_json::to_value(evaluate(&source(text), "result").unwrap()).unwrap();
    assert_eq!(result, json!({"kind":"int","value":1}));
}

#[test]
fn cancellation_and_resource_bounds_stop_evaluation() {
    use transform_core::{Control, evaluate_with_control};
    let cancelled = Control::default();
    cancelled.cancel();
    assert_eq!(
        evaluate_with_control(&source("const result = 1;"), "result", &cancelled)
            .unwrap_err()
            .code,
        "cancelled"
    );
    let bounded = Control::new(2);
    assert_eq!(
        evaluate_with_control(&source("const result = 1 + 2 + 3;"), "result", &bounded)
            .unwrap_err()
            .code,
        "resource-limit"
    );
    let recursive = source("function recur() { return recur(); } const result = recur();");
    assert_eq!(evaluate(&recursive, "result").unwrap_err().code, "resource-limit");
}

#[test]
fn generated_data_consumes_the_work_budget() {
    use std::fmt::Write;
    let mut outcomes = Vec::new();
    for array in [false, true] {
        let mut text = if array { "const s0 = [1];" } else { "const s0 = 'x';" }.to_owned();
        for index in 1..=12 {
            let previous = index - 1;
            if array {
                write!(text, "const s{index} = [...s{previous}, ...s{previous}];").unwrap();
            } else {
                write!(text, "const s{index} = s{previous} + s{previous};").unwrap();
            }
        }
        text.push_str("const result = s12;");
        let result =
            transform_core::evaluate_with_control(&source(&text), "result", &transform_core::Control::new(128));
        outcomes.push(result.err().map(|error| error.code));
    }
    assert_eq!(
        outcomes,
        vec![Some("resource-limit".into()), Some("resource-limit".into())]
    );
}
