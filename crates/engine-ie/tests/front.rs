//! The front end refuses a construct outside the subset and a type error at compile time, each with the position
//! of the offending source.

mod common;

use common::compile_mod;

/// The one diagnostic a refused fixture carries, as `(line, column, message)`.
fn refusal(name: &str, source: &str) -> (usize, usize, String) {
    let Err(diagnostics) = compile_mod(name, source) else {
        panic!("{name}: the fixture compiled");
    };
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let d = &diagnostics[0];
    assert!(d.path.ends_with("mod.ts"), "{d}");
    (d.line, d.column, d.message.clone())
}

const ITEM_MOD: &str = r#"import type { Game } from "./api/generated.ts";
export default function main(game: Game): number {
    const item = game.item("sw1h01");
    BODY
    return 0;
}
"#;

fn item_mod(body: &str) -> String {
    ITEM_MOD.replace("BODY", body)
}

#[test]
fn compiles_a_mod_reading_and_writing_typed_fields() {
    let program = compile_mod("typed-fields", &item_mod("item.enchantment = item.enchantment + 1;"));
    assert!(program.is_ok(), "{:?}", program.err());
}

#[test]
fn refuses_a_misspelled_field() {
    let (line, column, message) = refusal("field-typo", &item_mod("item.enchantmnt = 1;"));
    assert_eq!((line, column), (4, 5));
    assert!(message.contains("enchantmnt"), "{message}");
}

#[test]
fn refuses_a_string_where_the_field_is_a_number() {
    let (line, column, message) = refusal("string-for-number", &item_mod(r#"item.enchantment = "3";"#));
    assert_eq!((line, column), (4, 24));
    assert_eq!(message, "string is not assignable to number");
}

#[test]
fn refuses_a_generator() {
    let source = r#"function* names(): Generator<string> {
    yield "a";
}
export default function main(): number {
    for (const n of names()) return n.length;
    return 0;
}
"#;
    let (line, column, message) = refusal("generator", source);
    assert_eq!((line, column), (1, 1));
    assert_eq!(message, "generator and async functions are outside the subset");
}

#[test]
fn refuses_a_regular_expression_literal() {
    let source = r#"export default function main(): number {
    const pattern = /b/;
    return 0;
}
"#;
    let (line, column, message) = refusal("regex-literal", source);
    assert_eq!((line, column), (2, 21));
    assert_eq!(message, "a regular expression literal is outside the subset");
}

#[test]
fn refuses_a_data_view() {
    let source = r#"export default function main(): number {
    const view = new DataView(new ArrayBuffer(4));
    return view.getUint32(0, true);
}
"#;
    let (line, column, message) = refusal("data-view", source);
    assert_eq!((line, column), (2, 22));
    assert!(message.contains("DataView"), "{message}");
}

#[test]
fn refuses_division_since_numbers_are_integers() {
    let source = r#"export default function main(): number {
    return 7 / 2;
}
"#;
    let (line, column, message) = refusal("division", source);
    assert_eq!((line, column), (2, 12));
    assert!(message.contains("outside the subset"), "{message}");
}

#[test]
fn refuses_a_link_after_optional_chaining() {
    let source = r#"interface Inner { n: number }
interface Outer { inner: Inner }
export default function main(): number {
    const m = new Map<string, Outer>();
    const n = m.get("a")?.inner.n;
    return n ?? 0;
}
"#;
    let (line, column, message) = refusal("after-optional", source);
    assert_eq!((line, column), (5, 15));
    assert_eq!(
        message,
        "a member access or call after `?.` in the same chain is outside the subset"
    );
}

#[test]
fn refuses_an_import_other_than_the_api() {
    let source = r#"import fs from "node:fs";
export default function main(): number {
    return fs.readFileSync("x").length;
}
"#;
    let (line, column, message) = refusal("node-import", source);
    assert_eq!((line, column), (1, 1));
    assert!(message.contains("only the API and the host modules"), "{message}");
}
