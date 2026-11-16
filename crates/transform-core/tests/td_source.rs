use transform_core::{dialog::Destination, td_source::parse_td_source};

#[test]
fn source_content_keeps_original_bytes_and_shared_destinations() {
    let text = "// \u{1f600}\r\nif (enabled) { function start(){say(tra(next + 1));reply(tra(2)).goTo(end);} }\r\nfunction end(){}\r\nbegin(\"D\",[start,end]);";
    let model = parse_td_source(text);
    assert_eq!(model.text, text);
    let state = &model.states[0];
    assert_eq!(state.content.trigger.0[0][0].call.text, "enabled");
    assert_eq!(state.content.texts[0].text, "@next + 1");
    assert_eq!(
        state.content.transitions[0].content.destination,
        Destination::Local("end".into())
    );
    let range = state.range;
    assert_eq!(
        &model.text[range.start.byte as usize..range.end.byte as usize],
        "function start(){say(tra(next + 1));reply(tra(2)).goTo(end);}"
    );
    let wire = model.dialog_data();
    assert_eq!(
        wire.states[0].range.start as usize,
        text[..range.start.byte as usize].encode_utf16().count()
    );
    assert_eq!(
        wire.states[0].range.end as usize,
        text[..range.end.byte as usize].encode_utf16().count()
    );
}

#[test]
fn malformed_source_never_exposes_recovered_ranges() {
    for text in [
        "function start(){say(tra(1)); function swallowed(){exit();}",
        "function start(){goTo(; } function later(){}",
        "function start(){} /* unterminated",
    ] {
        let model = parse_td_source(text);
        assert_eq!(model.text, text);
        assert!(model.states.is_empty());
        assert!(model.blocks.is_empty());
        assert!(model.wiring.refs.is_empty());
        assert!(model.wiring.list_insert.is_none());
    }
}

#[test]
fn source_line_labels_use_lf_without_changing_core_coordinates() {
    let text = "function a(){}\u{2028}function b(){exit();}\rfunction c(){}\nbegin(\"D\",[a,b,c]);";
    let model = parse_td_source(text);
    assert_eq!(model.states[1].range.start.line, 1);
    assert_eq!(model.states[2].range.start.line, 2);
    let wire = model.dialog_data();
    assert_eq!(wire.states.iter().map(|s| s.line).collect::<Vec<_>>(), [1, 1, 1]);
    assert_eq!(wire.blocks[0].line, 2);
}
