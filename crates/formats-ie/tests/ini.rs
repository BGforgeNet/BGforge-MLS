use formats_ie::ini::Document;

#[test]
fn keeps_source_unknown_sections_and_duplicate_values() {
    let bytes = b"// comment\r\n[General]\r\nanimation_type=a000\r\n[Monster]\r\nReSrEf=old\r\nresref=NEW\r\nx=\x80\r\n[extra]\r\nunknown=a=b\r\n";
    let doc = Document::decode(bytes);
    assert_eq!(doc.source.original(), bytes);
    assert_eq!(doc.sections, ["general", "monster", "extra"]);
    assert_eq!(doc.value("MONSTER", "resref"), Some("NEW"));
    assert_eq!(doc.value("extra", "unknown"), Some("a=b"));
    assert_eq!(doc.entries.len(), 5);
    assert_eq!(doc.value("monster", "x"), Some("\u{20ac}"));
}

#[test]
fn does_not_treat_inline_comments_or_semicolons_as_syntax() {
    let doc = Document::decode(b"x=1 // tail\n;y=2\n[ a ]\nx=\n[general] ignored\nz=3\n");
    assert_eq!(doc.value("", "x"), Some("1 // tail"));
    assert_eq!(doc.value("", ";y"), Some("2"));
    assert_eq!(doc.value(" a ", "x"), Some(""));
    assert_eq!(doc.value(" a ", "z"), Some("3"));
}
