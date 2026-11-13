use formats_ie::text_resource::Encoding;
use formats_ie::two_da;

#[test]
fn archive_table_keeps_positional_headers_and_extra_cells() {
    let doc = two_da::decode(
        b"2DA V1.0\r\n*\r\n  A B\r\nzero X Y Z\r\n\r\none\r\n",
        Encoding::Windows1252,
        true,
    );
    let table = doc.table();
    assert_eq!(table.columns, ["A", "B"]);
    assert_eq!(table.rows[0].name, "zero");
    assert_eq!(table.rows[0].cells, ["X", "Y", "Z"]);
    assert_eq!(table.rows[1].name, "one");
    assert!(!doc.diagnostics.is_empty());
    assert_eq!(
        doc.source.original(),
        b"2DA V1.0\r\n*\r\n  A B\r\nzero X Y Z\r\n\r\none\r\n"
    );
}

#[test]
fn installer_matches_weidu_zero_minimum_and_whitespace_rows() {
    assert_eq!(
        two_da::entries("\r\nA B\r\n\r\n \t\nC\n", 0),
        vec![vec!["A", "B"], vec![], vec!["C"]]
    );
    assert_eq!(two_da::entries("\r\nA B\r\n\r\n \t\nC\n", 2), vec![vec!["A", "B"]]);
    assert!(two_da::entries("", 0).is_empty());
}

#[test]
fn formatting_preserves_final_cell_remainder_and_utf16_widths() {
    let input = "2DA\tV1.0\r\n*\r\n   A B\r\n0 x y  z\r\nlong q r\r\n";
    let output = two_da::format(input);
    assert_eq!(
        output.text,
        "2DA V1.0\n*\n        A    B\n0       x    y  z\nlong    q    r\n"
    );
    assert_eq!(output.warning, None);
    assert_eq!(two_da::format(&output.text).text, output.text);
    assert_eq!(two_da::format("\u{1f600} x\na y").text, "\u{1f600}    x\na     y\n");
}

#[test]
fn semantic_cells_use_utf16_and_original_bom_positions() {
    let doc = two_da::decode(
        "\u{feff}row \u{1f600} x\r\n  A B\nnext z".as_bytes(),
        Encoding::Utf8,
        false,
    );
    assert_eq!(doc.tokens(), vec![[0, 5, 2, 0], [0, 8, 1, 1], [2, 5, 1, 0]]);
}

#[test]
fn streaming_editor_matches_document_spans_and_findings() {
    for text in [
        "",
        "bad\n*\n A\n0 x y",
        "2DA V1.0\r\n*\r\n A B\r\n0 x y\r\n",
        "row \u{1f600} x\n",
        "row x\rother y",
        "row\tx\u{000b}y\u{000c}z",
    ] {
        let document = two_da::decode(text.as_bytes(), Encoding::Utf8, false);
        let editor = two_da::editor(text.as_bytes());
        assert_eq!(editor.tokens, document.tokens(), "{text:?}");
        assert_eq!(editor.diagnostics, document.diagnostics, "{text:?}");
    }
}

#[test]
fn malformed_sources_open_but_lossy_formatting_is_refused() {
    for bytes in [b"".as_slice(), b"2DA", b"not a table", b"\xff\xff"] {
        let doc = two_da::decode(bytes, Encoding::Utf8, false);
        assert_eq!(doc.source.original(), bytes);
    }
    assert_eq!(
        two_da::format("\u{fffd}\u{fffd}bad").warning,
        Some("2DA formatter: encrypted file, skipping")
    );
    let doc = two_da::decode(b"2DA V1.0\n*\n A\n0 \xff", Encoding::Utf8, false);
    assert!(doc.source.invalid_encoding);
    assert!(!doc.diagnostics.is_empty());
}
