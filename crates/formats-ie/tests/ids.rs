use formats_ie::ids::{self, Profile};
use formats_ie::text_resource::{Encoding, Source};

#[test]
fn ordered_aliases_and_complete_remainders_survive_bad_rows() {
    let doc = ids::decode(
        b"IDS V1.0\r\n3\r\n8 Dialogue(O:Object*)\r\nbroken\r\n8 Dialog(O:Object*)\r\n3 Arrow Exploding\r\n",
        Profile::Archive,
    );
    assert_eq!(
        doc.entries.iter().map(|r| (r.value, doc.name(r))).collect::<Vec<_>>(),
        vec![
            (8.0, "Dialogue(O:Object*)"),
            (8.0, "Dialog(O:Object*)"),
            (3.0, "Arrow Exploding")
        ]
    );
    assert_eq!(doc.diagnostics.len(), 1);
    assert_eq!(doc.diagnostics[0].span.start.line, 3);
    assert_eq!(doc.diagnostics[0].span.end.character, 6);
    assert_eq!(
        doc.source.original(),
        b"IDS V1.0\r\n3\r\n8 Dialogue(O:Object*)\r\nbroken\r\n8 Dialog(O:Object*)\r\n3 Arrow Exploding\r\n"
    );
}

#[test]
fn empty_and_incomplete_tables_open() {
    for input in [b"".as_slice(), b"IDS", b"1", b"not a row", b"\xff\xff"] {
        assert!(ids::decode(input, Profile::Archive).entries.is_empty());
    }
}

#[test]
fn archive_numbers_keep_javascript_integer_semantics() {
    let doc = ids::decode(b"0x10 HEX\n0o10 OCT\n0b10 BIN\n-2 SIGNED\n1.0 INT\n1e3 EXP\n1e20 LARGE\n0.5 FRACTION\n-0x10 BAD\nInfinity BAD\n", Profile::Archive);
    assert_eq!(
        doc.entries.iter().map(|r| r.value).collect::<Vec<_>>(),
        vec![16.0, 8.0, 2.0, -2.0, 1.0, 1000.0, 1e20]
    );
}

#[test]
fn animation_keeps_first_hex_code_and_ignores_trailing_tokens() {
    let doc = ids::decode(
        b"IDS\n0x10 chmc comment\n0x10 CHMB\n16 DECIMAL\n0x11suffix ab\n",
        Profile::Animation,
    );
    assert_eq!(
        doc.entries.iter().map(|r| (r.value, doc.name(r))).collect::<Vec<_>>(),
        vec![(16.0, "CHMC"), (17.0, "AB")]
    );
}

#[test]
fn xor_and_windows_1252_preserve_raw_byte_ranges() {
    // First four key bytes applied to "1 X" followed by the euro byte.
    let bytes = [0xff, 0xff, 0xb9, 0x88, 0xd7, 0x3a];
    let doc = ids::decode(&bytes, Profile::Archive);
    assert_eq!(doc.name(&doc.entries[0]), "X\u{20ac}");
    assert!(doc.source.encrypted);
    assert_eq!(doc.source.non_ascii, 1);
    assert_eq!(doc.source.span(doc.entries[0].range.clone()).byte_start, 2);
    assert_eq!(doc.source.span(doc.entries[0].range.clone()).byte_end, 6);
    assert!(ids::decode(&bytes, Profile::Animation).entries.is_empty());
}

#[test]
fn spans_count_utf16_units_and_keep_bom_and_line_endings() {
    let source = Source::decode("\u{feff}A\u{1f600}\r\nB\rC".as_bytes(), Encoding::Utf8, false);
    let span = source.span(4..8);
    assert_eq!(span.start.character, 2);
    assert_eq!(span.end.character, 4);
    assert_eq!(source.span(10..11).start.line, 1);
    assert_eq!(source.span(12..13).start.line, 2);
}

#[test]
fn native_symbol_numbers_keep_their_domain() {
    assert_eq!(ids::native_integer("0xffffffff"), Some(4_294_967_295));
    assert_eq!(ids::native_integer("1e20"), None);
}

#[test]
fn large_prefixed_values_round_once_like_javascript() {
    assert_eq!(ids::integer("0x2000000000000101"), Some(2_f64.powi(61) + 512.0));
}

#[test]
fn lazy_ascii_positions_keep_crlf_lone_cr_and_source_identity() {
    let source = Source::decode(b"A\r\nB\rC\n", Encoding::Utf8, false);
    let before = source.clone();
    let expected = [(0, 0), (0, 1), (1, 0), (1, 0), (1, 1), (2, 0), (2, 1), (3, 0)];
    for (offset, (line, character)) in expected.into_iter().enumerate() {
        let span = source.span(offset..offset);
        assert_eq!((span.start.line, span.start.character), (line, character));
        assert_eq!(span.byte_start, offset);
    }
    assert_eq!(source, before);
}
