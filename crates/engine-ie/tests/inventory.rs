//! The inventory counts each kind of construct a script uses, operators by operator, and refuses a script that
//! does not parse.

use engine_ie::inventory::inventory;

const SOURCE: &str = r#"
import type { Game } from "./generated.ts";
export default function main(game: Game): number {
    const names = game.names("itm").map((n) => n.toLowerCase());
    const seen = new Map<string, number>();
    for (const n of names) seen.set(n, (seen.get(n) ?? 0) + 1);
    return Math.round(names.length >>> 0);
}
"#;

#[test]
fn counts_nodes_operators_methods_constructors_statics_and_imports() -> Result<(), String> {
    let found = inventory("sample.ts", SOURCE)?;
    assert_eq!(found.nodes.get("ForOfStatement"), Some(&1));
    assert_eq!(found.nodes.get("BinaryExpression(>>>)"), Some(&1));
    assert_eq!(found.nodes.get("LogicalExpression(??)"), Some(&1));
    assert_eq!(found.methods.get("map"), Some(&1));
    assert_eq!(found.methods.get("set"), Some(&1));
    assert_eq!(found.constructors.get("Map"), Some(&1));
    assert_eq!(found.statics.get("Math.round"), Some(&1));
    assert_eq!(found.imports.get("./generated.ts"), Some(&vec!["Game".to_owned()]));
    Ok(())
}

#[test]
fn refuses_a_script_that_does_not_parse() {
    let refused = inventory("broken.ts", "const = ;");
    assert!(refused.is_err_and(|e| e.starts_with("broken.ts: ")));
}
