use formats_ie::tra::{Document, Kind};

#[test]
fn reads_variants_and_preserves_source() {
    let text = "/* h */ @01 = ~male~ ^ bare [M] %female% [F]\r\n@2 = @01\n@3 = #5\n@4 = (AT ~name~)\n";
    let doc = Document::read(text);
    assert_eq!(doc.encode(), text.as_bytes());
    assert_eq!(doc.entries.len(), 4);
    assert_eq!(doc.source(&doc.entries[0]), "malebare");
    assert_eq!(doc.source(&doc.entries[1]), "malebare");
    assert_eq!(doc.entries[2].kind, Kind::Tlk);
    assert_eq!(doc.entries[3].kind, Kind::At);
    assert_eq!(
        doc.entries[0].female.as_ref().map(|v| &text[v.range.clone()]),
        Some("%female%")
    );
    assert_eq!(
        doc.entries[0]
            .sounds
            .iter()
            .map(|r| &text[r.clone()])
            .collect::<Vec<_>>(),
        ["[M]", "[F]"]
    );
}

#[test]
fn recovers_readable_entries_and_retains_unclosed_range() {
    let text = "@1 = ~one~\n@2 = \"oops\n@3 = ~three~\n";
    let doc = Document::read(text);
    assert_eq!(
        doc.entries.iter().map(|e| &text[e.key.clone()]).collect::<Vec<_>>(),
        ["1", "3"]
    );
    assert_eq!(doc.unclosed_at, Some(16));
    assert!(!doc.diagnostics.is_empty());
    assert_eq!(doc.encode(), text.as_bytes());
}

#[test]
fn plans_combined_edits_and_refuses_unsafe_append() {
    use formats_ie::tra::write::{Mode, edit};
    let text = "// h\r\n@1 = ~male~ [M] ~female~ [F]\r\n";
    let messages = [("1", "new~text"), ("2", "next")];
    let plan = edit(text, &messages, Mode::Update).unwrap();
    assert_eq!(
        plan.render(text, &messages),
        "// h\r\n@1 = \"new~text\" [M] ~female~ [F]\r\n@2 = ~next~\n"
    );
    assert!(edit("@1 = \"open", &[("2", "next")], Mode::Append).is_err());
}

#[test]
fn formats_without_touching_string_interiors() {
    use formats_ie::tra::write::format;
    let text = "\u{feff}@ 01=~a\r\nb~   \r\n\n\n@2= %c%  // x  \n";
    let (plan, warning) = format(text);
    assert_eq!(warning, None);
    assert_eq!(plan.render(text, &[]), "@01 = ~a\r\nb~\n\n@2 = %c%  // x\n");
}

#[test]
fn write_and_installer_errors_are_typed_and_keep_their_messages() {
    use formats_ie::tra::{installer, write};
    fn error_type<T: std::error::Error + Send + Sync + 'static>() {}
    error_type::<installer::Error>();
    error_type::<write::Error>();
    let error = write::edit("@1 = \"open", &[("2", "next")], write::Mode::Append).unwrap_err();
    assert_eq!(error, write::Error::Unclosed { line: 1 });
    assert_eq!(
        error.to_string(),
        "line 1 opens a string or comment that never closes; close it before adding entries"
    );
}

#[test]
fn resolves_only_sixteen_hops_and_uses_the_last_lexical_key() {
    let text = "@01 = ~zero~\n@1 = @2\n@2 = ~old~\n@2 = ~new~\n@3 = @4\n@4 = @3\n";
    let doc = Document::read(text);
    assert_eq!(doc.source(&doc.entries[1]), "new");
    assert_eq!(doc.source(&doc.entries[4]), "@4");
}
