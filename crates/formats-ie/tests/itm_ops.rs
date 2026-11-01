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
    // The stray offset is reported, not refused: nothing is read there.
    let (stray, diagnostics) = decode(&source).unwrap();
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        vec![Code::EmptySectionOffsetOutsideFile]
    );
    let encoded = stray.encode().unwrap();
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
fn inserting_an_effect_inside_its_owner_matches_the_typescript_insert_before() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(doc.insert_effect(Owner::Ability(0), 1), Ok(2));
    assert_eq!(doc.bytes(), fixture("two-abilities.insert-effect-before-2.itm"));
}

#[test]
fn inserting_an_effect_at_its_owners_count_is_adding_it() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(doc.insert_effect(Owner::Ability(1), 1), Ok(4));
    assert_eq!(doc.bytes(), fixture("two-abilities.add-effect-ability-1.itm"));
}

#[test]
fn duplicating_an_effect_copies_it_into_its_owner_as_typescript_does() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(doc.duplicate_effect(0), Ok(1));
    assert_eq!(doc.bytes(), fixture("two-abilities.duplicate-effect-0.itm"));
}

#[test]
fn moving_an_effect_by_one_inside_its_owner_swaps_it_as_typescript_does() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    doc.move_effect(2, 1).unwrap();
    assert_eq!(doc.bytes(), fixture("two-abilities.reorder-effect-2-up.itm"));
}

#[test]
fn an_effect_cannot_move_out_of_its_owners_range() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    let before = doc.clone();
    // Ability 0 owns effects 1 and 2; effect 3 is ability 1's, effect 0 the equipping range's.
    assert_eq!(doc.move_effect(1, 3).map_err(|d| d.code), Err(Code::IndexOutOfRange));
    assert_eq!(doc.move_effect(2, 0).map_err(|d| d.code), Err(Code::IndexOutOfRange));
    assert_eq!(doc.move_effect(0, 1).map_err(|d| d.code), Err(Code::IndexOutOfRange));
    assert_eq!(doc, before);
}

#[test]
fn duplicating_an_ability_copies_it_and_its_effects_as_typescript_does() {
    let mut doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(doc.duplicate_ability(0), Ok(1));
    assert_eq!(doc.bytes(), fixture("two-abilities.duplicate-ability-0.itm"));
}

#[test]
fn moving_an_ability_by_one_swaps_it_and_its_effects_as_typescript_does() {
    let expected = fixture("two-abilities.reorder-ability-0-down.itm");
    let mut down = doc(&fixture("two-abilities.itm"));
    down.move_ability(0, 1).unwrap();
    assert_eq!(down.bytes(), expected);
    let mut up = doc(&fixture("two-abilities.itm"));
    up.move_ability(1, 0).unwrap();
    assert_eq!(up.bytes(), expected);
}

/// The fixture with a third ability, range 7, owning one effect of opcode 9 after the others.
fn three_abilities() -> Doc {
    let mut doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(doc.insert_ability(2), Ok(2));
    assert_eq!(doc.add_effect(Owner::Ability(2)), Ok(4));
    for (place, name, value) in [(Place::Ability(2), "range", 7), (Place::Effect(4), "opcode", 9)] {
        doc.set(place, name, &Value::Int(value))
            .unwrap_or_else(|refused| panic!("{refused}"));
    }
    doc
}

fn get(doc: &Doc, place: Place, name: &str) -> Value {
    doc.get(place, name).unwrap_or_else(|refused| panic!("{refused}"))
}

fn opcodes(doc: &Doc) -> Vec<Value> {
    let SectionState::Readable { count, .. } = doc.effects() else {
        panic!("effects unreadable");
    };
    (0..count).map(|i| get(doc, Place::Effect(i), "opcode")).collect()
}

fn ability(doc: &Doc, i: usize) -> [Value; 3] {
    ["range", "featureBlockIndex", "featureBlockCount"].map(|name| get(doc, Place::Ability(i), name))
}

#[test]
fn moving_an_ability_past_others_lays_the_effects_out_in_the_new_order() {
    let source = three_abilities();
    let mut doc = source.clone();
    doc.move_ability(2, 0).unwrap();
    let int = Value::Int;
    // Equipping effect 1, then ability 2's effect 9, then ability 0's 2 and 3, then ability 1's 4.
    assert_eq!(opcodes(&doc), [1, 9, 2, 3, 4].map(int));
    assert_eq!(ability(&doc, 0), [int(7), int(1), int(1)]);
    assert_eq!(ability(&doc, 1), [int(5), int(2), int(2)]);
    assert_eq!(ability(&doc, 2), [int(6), int(4), int(1)]);
    doc.move_ability(0, 2).unwrap();
    assert_eq!(doc.bytes(), source.bytes());
}

#[test]
fn inserting_an_ability_adds_a_zeroed_record_owning_no_effects() {
    let source = fixture("two-abilities.itm");
    let mut doc = doc(&source);
    assert_eq!(doc.insert_ability(1), Ok(1));
    let int = Value::Int;
    assert_eq!(ability(&doc, 0), [int(5), int(1), int(2)]);
    // Its range starts where ability 0's ends.
    assert_eq!(ability(&doc, 1), [int(0), int(3), int(0)]);
    assert_eq!(ability(&doc, 2), [int(6), int(3), int(1)]);
    assert_eq!(doc.get(Place::Ability(1), "attackType"), Ok(int(0)));
    assert_eq!(doc.abilities(), SectionState::Readable { offset: 0x72, count: 3 });
    let bytes = doc.bytes();
    assert_eq!(bytes.len(), source.len() + 0x38);
    assert_eq!(bytes[0x72 + 0x38..0x72 + 0x38 + 0x1e], [0; 0x1e]);
    // The effects move down by one ability record and are otherwise untouched.
    assert_eq!(bytes[0xe2 + 0x38..], source[0xe2..]);
}

#[test]
fn effect_ranges_are_read_from_the_header_and_each_ability() {
    let doc = doc(&fixture("two-abilities.itm"));
    assert_eq!(
        doc.effect_ranges(),
        [
            (Owner::Equipping, 0, 1),
            (Owner::Ability(0), 1, 2),
            (Owner::Ability(1), 3, 1)
        ]
    );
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
    let refused = [
        doc.insert_ability(3).map(|_| ()),
        doc.duplicate_ability(2).map(|_| ()),
        doc.move_ability(0, 2),
        doc.move_ability(2, 0),
        doc.insert_effect(Owner::Ability(2), 0).map(|_| ()),
        doc.insert_effect(Owner::Ability(0), 3).map(|_| ()),
        doc.duplicate_effect(4).map(|_| ()),
        doc.move_effect(4, 3),
        doc.move_effect(3, 4),
    ];
    for result in refused {
        assert_eq!(result.map_err(|d| d.code), Err(Code::IndexOutOfRange));
    }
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
    assert_eq!(doc.insert_ability(0).map_err(|d| d.code), Err(Code::SectionUnreadable));
    assert_eq!(doc.move_ability(0, 1).map_err(|d| d.code), Err(Code::SectionUnreadable));
    assert_eq!(
        doc.duplicate_effect(0).map_err(|d| d.code),
        Err(Code::SectionUnreadable)
    );
}
