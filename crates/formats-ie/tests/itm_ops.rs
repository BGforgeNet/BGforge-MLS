//! Encode and the structure operations, against what the TypeScript writer and structure ops produce. The fixtures
//! under `tests/fixtures/` come from `pnpm exec tsx binary/test/tools/itm-ops-fixtures.ts`.

use std::path::Path;

use formats_ie::diagnostic::Code;
use formats_ie::itm::{Doc, Owner, Place, SectionState, Value, decode};

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn doc(bytes: &[u8]) -> Doc {
    match decode(bytes) {
        Ok((doc, diagnostics)) => {
            assert_eq!(diagnostics, vec![]);
            doc
        }
        Err(refused) => panic!("refused: {refused}"),
    }
}

#[test]
fn a_canonical_file_encodes_to_itself() {
    let source = fixture("two-abilities.itm");
    assert_eq!(doc(&source).encode().unwrap(), source);
}

#[test]
fn a_set_field_is_encoded() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    doc.set(Place::Header, "price", &Value::Int(99)).unwrap();
    assert_eq!(doc.encode().unwrap()[0x34..0x38], 99u32.to_le_bytes());
}

#[test]
fn a_zero_ability_file_with_a_stray_abilities_offset_encodes_it_as_the_header_end() {
    let mut source = fixture("two-abilities.itm");
    source.truncate(0x72);
    source[0x64..0x68].copy_from_slice(&0xa2u32.to_le_bytes());
    source[0x68..0x6a].copy_from_slice(&0u16.to_le_bytes());
    source[0x6a..0x6e].copy_from_slice(&0x72u32.to_le_bytes());
    source[0x70..0x72].copy_from_slice(&0u16.to_le_bytes());
    let encoded = doc(&source).encode().unwrap();
    assert_eq!(encoded[0x64..0x68], 0x72u32.to_le_bytes());
    assert_eq!(encoded[..0x64], source[..0x64]);
    assert_eq!(encoded[0x68..], source[0x68..]);
}

#[test]
fn removing_an_ability_drops_its_effects_and_relinks_the_rest_as_typescript_does() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    doc.remove_ability(0).unwrap();
    assert_eq!(doc.bytes(), fixture("two-abilities.remove-ability-0.itm"));
    assert_eq!(doc.abilities(), SectionState::Readable { offset: 0x72, count: 1 });
    assert_eq!(doc.get(Place::Ability(0), "range"), Ok(Value::Int(6)));
}

#[test]
fn removing_an_effect_shrinks_its_owner_as_typescript_does() {
    let mut equipping = doc(&fixture("two-abilities.itm"));
    equipping.remove_effect(0).unwrap();
    assert_eq!(equipping.bytes(), fixture("two-abilities.remove-effect-0.itm"));

    let mut ability = doc(&fixture("two-abilities.itm"));
    ability.remove_effect(2).unwrap();
    assert_eq!(ability.bytes(), fixture("two-abilities.remove-effect-2.itm"));
}

#[test]
fn adding_an_effect_appends_it_to_its_owner_as_typescript_does() {
    let mut equipping = doc(&fixture("two-abilities.itm"));
    assert_eq!(equipping.add_effect(Owner::Equipping), Ok(1));
    assert_eq!(equipping.bytes(), fixture("two-abilities.add-effect-equipping.itm"));

    let mut ability = doc(&fixture("two-abilities.itm"));
    assert_eq!(ability.add_effect(Owner::Ability(1)), Ok(4));
    assert_eq!(ability.bytes(), fixture("two-abilities.add-effect-ability-1.itm"));
}

#[test]
fn an_op_on_a_missing_record_is_refused_and_changes_nothing() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    let before = doc.clone();
    assert_eq!(doc.remove_ability(2).map_err(|d| d.code), Err(Code::IndexOutOfRange));
    assert_eq!(doc.remove_effect(4).map_err(|d| d.code), Err(Code::IndexOutOfRange));
    assert_eq!(
        doc.add_effect(Owner::Ability(2)).map_err(|d| d.code),
        Err(Code::IndexOutOfRange)
    );
    assert_eq!(doc, before);
}

#[test]
fn an_op_that_would_break_the_effect_partition_is_refused() {
    // Ability 1's range moved to start at 2 overlaps ability 0's [1, 3) and leaves effect 3 unowned.
    let mut source = fixture("two-abilities.itm");
    let ability1 = 0x72 + 0x38;
    source[ability1 + 0x20..ability1 + 0x22].copy_from_slice(&2u16.to_le_bytes());
    let mut doc = doc(&source);
    let before = doc.clone();
    // No range owns effect 3, so there is no owner to shrink.
    assert_eq!(doc.remove_effect(3).map_err(|d| d.code), Err(Code::EffectPartition));
    // Removing effect 1 shrinks ability 0 to [1, 2) and moves ability 1 to [1, 2): the result overlaps.
    assert_eq!(doc.remove_effect(1).map_err(|d| d.code), Err(Code::EffectPartition));
    assert_eq!(doc, before);
}

#[test]
fn an_unreadable_section_refuses_encode_and_ops() {
    let mut source = fixture("two-abilities.itm");
    source.extend([0; 17]);
    let (mut doc, _) = decode(&source).unwrap();
    assert_eq!(doc.encode().map_err(|d| d.code), Err(Code::SectionUnreadable));
    assert_eq!(
        doc.add_effect(Owner::Equipping).map_err(|d| d.code),
        Err(Code::SectionUnreadable)
    );
}
