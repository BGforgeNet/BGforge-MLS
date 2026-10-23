//! `validate`: structural findings as errors, the spec's value checks as warnings.

use std::path::Path;

use formats_ie::diagnostic::{Code, Severity};
use formats_ie::itm::{Place, Value, decode};

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn a_clean_file_has_no_finding() {
    let (doc, _) = decode(&fixture("two-abilities.itm")).unwrap();
    assert_eq!(doc.validate(), vec![]);
}

#[test]
fn a_value_outside_a_closed_enum_is_a_warning_at_its_path() {
    let (mut doc, _) = decode(&fixture("two-abilities.itm")).unwrap();
    // Attack type lists 0 to 4; the codec holds any byte, so the setter accepts 9 and validate flags it.
    doc.set(Place::Ability(1), "attackType", &Value::Int(9)).unwrap();
    let findings = doc.validate();
    assert_eq!(findings.len(), 1);
    assert_eq!(
        (findings[0].severity, findings[0].code),
        (Severity::Warning, Code::EnumUnknown)
    );
    assert_eq!(
        findings[0].path.map(|p| p.to_string()),
        Some("abilities[1].attackType".to_owned())
    );
}

#[test]
fn a_value_in_an_open_enum_is_not_checked() {
    let (mut doc, _) = decode(&fixture("two-abilities.itm")).unwrap();
    // Opcodes are an open enum: the table is advisory, so no value is flagged.
    doc.set(Place::Effect(0), "opcode", &Value::Int(0xfffe)).unwrap();
    assert_eq!(doc.validate(), vec![]);
}

#[test]
fn a_structural_fault_is_an_error() {
    let mut bytes = fixture("two-abilities.itm");
    bytes.extend([0; 17]);
    let (doc, _) = decode(&bytes).unwrap();
    let findings = doc.validate();
    assert_eq!(
        findings.iter().map(|f| (f.severity, f.code)).collect::<Vec<_>>(),
        vec![(Severity::Error, Code::EffectsMisaligned)]
    );
}
