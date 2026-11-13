//! CRE decode, encode and item operations. Encode and removal are checked against the TypeScript writer and item
//! removal (fixtures from `pnpm exec tsx binary/test/tools/cre-ops-fixtures.ts`); add and replace against WeiDU's
//! `ADD_CRE_ITEM` and `REPLACE_CRE_ITEM` as their source states them.

use std::path::Path;

use formats_ie::cre::{Doc, NewItem, Place, Refused, SELECTED_WEAPON_SLOT, Section, Value, decode, slot_label};
use formats_ie::diagnostic::Code;

const WEAPON_1: usize = 9;
const SHIELD: usize = 2;
const INVENTORY_1: usize = 21;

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

fn item(doc: &Doc, index: usize) -> Vec<u8> {
    match doc.get(Place::Record(Section::Items, index), "item") {
        Ok(Value::Chars(bytes)) => bytes,
        other => panic!("item {index}: {other:?}"),
    }
}

fn slots(doc: &Doc, wanted: &[usize]) -> Vec<i64> {
    wanted
        .iter()
        .map(|&s| match doc.slot(s) {
            Ok(value) => value,
            Err(d) => panic!("slot {s}: {d}"),
        })
        .collect()
}

#[test]
fn a_canonical_creature_encodes_to_itself() {
    let source = fixture("four-items.cre");
    assert_eq!(doc(&source).encode().unwrap(), source);
}

#[test]
fn removing_an_item_matches_the_typescript_removal() {
    let mut doc = doc(&fixture("four-items.cre"));
    doc.remove_item(1).unwrap();
    assert_eq!(doc.encode().unwrap(), fixture("four-items.remove-item-1.cre"));
}

#[test]
fn removing_an_item_empties_its_slot_and_shifts_later_ones_but_not_the_selected_weapon() {
    let mut doc = doc(&fixture("four-items.cre"));
    doc.remove_item(1).unwrap();
    assert_eq!(slots(&doc, &[1, WEAPON_1, SHIELD, INVENTORY_1]), [0, -1, 1, 2]);
    assert_eq!(doc.slot(SELECTED_WEAPON_SLOT).unwrap(), 0);
    assert_eq!(doc.count(Section::Items), Some(3));
}

#[test]
fn a_two_handed_weapon_added_to_an_emptied_weapon_slot_moves_the_shield_and_is_selected() {
    // The jarevia.cre case: DELETE_CRE_ITEM empties Weapon 1, then REPLACE_CRE_ITEM finds no item there and adds.
    let mut doc = doc(&fixture("four-items.cre"));
    doc.remove_item(1).unwrap();
    let halberd = NewItem {
        resref: b"halb03",
        charges: [0, 0, 0],
        flags: 0,
    };
    let index = doc.replace_item(&halberd, &[WEAPON_1], true, true).unwrap();
    assert_eq!(index, 3);
    assert_eq!(item(&doc, 3), b"HALB03");
    // The shield goes to the first free inventory slot; the potion keeps Inventory 1.
    assert_eq!(
        slots(&doc, &[WEAPON_1, SHIELD, INVENTORY_1, INVENTORY_1 + 1]),
        [3, -1, 2, 1]
    );
    assert_eq!(doc.slot(SELECTED_WEAPON_SLOT).unwrap(), 0);
    assert_eq!(slot_label(WEAPON_1), Some("Weapon 1"));
}

#[test]
fn replacing_the_item_in_an_occupied_slot_rewrites_its_record_in_place() {
    let mut doc = doc(&fixture("four-items.cre"));
    let sword = NewItem {
        resref: b"SW1H02",
        charges: [3, 0, 0],
        flags: 1,
    };
    assert_eq!(doc.replace_item(&sword, &[WEAPON_1], false, false).unwrap(), 1);
    assert_eq!(item(&doc, 1), b"SW1H02");
    assert_eq!(
        doc.get(Place::Record(Section::Items, 1), "quantity1").unwrap(),
        Value::Int(3)
    );
    assert_eq!(
        doc.get(Place::Record(Section::Items, 1), "itemFlags").unwrap(),
        Value::Int(1)
    );
    assert_eq!(doc.count(Section::Items), Some(4));
}

#[test]
fn adding_into_an_occupied_slot_moves_its_item_to_the_inventory() {
    let mut doc = doc(&fixture("four-items.cre"));
    let sword = NewItem {
        resref: b"SW1H02",
        charges: [0, 0, 0],
        flags: 0,
    };
    assert_eq!(doc.add_item(&sword, &[WEAPON_1], false, false).unwrap(), 4);
    assert_eq!(slots(&doc, &[WEAPON_1, INVENTORY_1 + 1]), [4, 1]);
}

#[test]
fn a_slot_may_name_only_an_item_of_the_table() {
    let mut doc = doc(&fixture("four-items.cre"));
    let refused = doc.set_slot(INVENTORY_1, 4).unwrap_err();
    assert_eq!(refused.code, Code::IndexOutOfRange);
    doc.set_slot(INVENTORY_1, -1).unwrap();
    assert_eq!(doc.slot(INVENTORY_1).unwrap(), -1);
}

#[test]
fn an_empty_section_stored_past_the_end_of_the_file_warns_and_encodes_in_place() {
    // ohhghst1-3 store such an offset; the TypeScript parser refuses them.
    let mut source = fixture("four-items.cre");
    source[0x2b0..0x2b4].copy_from_slice(&0x3984u32.to_le_bytes()); // memorized spells, count 0
    let (doc, diagnostics) = decode(&source).unwrap();
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::EmptySectionOffsetOutsideFile]
    );
    let encoded = doc.encode().unwrap();
    let canonical = fixture("four-items.cre");
    assert_eq!(encoded[0x2b0..0x2b4], canonical[0x2b0..0x2b4]);
}

#[test]
fn a_section_past_the_end_of_the_file_is_unreadable_and_blocks_structure_changes() {
    let mut source = fixture("four-items.cre");
    source[0x2c0..0x2c4].copy_from_slice(&40u32.to_le_bytes()); // 40 items cannot fit
    let (mut doc, diagnostics) = decode(&source).unwrap();
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::SectionOutsideFile]
    );
    assert_eq!(doc.count(Section::Items), None);
    assert_eq!(doc.remove_item(0).unwrap_err().code, Code::SectionUnreadable);
    assert_eq!(doc.encode().unwrap_err().code, Code::SectionUnreadable);
}

#[test]
fn an_effect_version_other_than_0_or_1_is_refused() {
    let mut source = fixture("four-items.cre");
    source[0x33] = 2;
    assert_eq!(decode(&source).unwrap_err(), Refused::EffectVersion { found: 2 });
}

#[test]
fn the_unused_bits_of_a_packed_proficiency_byte_are_written_as_zero() {
    // Each proficiency byte packs two 3-bit values; the spec reads and writes only those six bits.
    let mut source = fixture("four-items.cre");
    source[0x73] = 0xff;
    assert_eq!(doc(&source).encode().unwrap()[0x73], 0x3f);
}

#[test]
fn derived_fields_and_identity_cannot_be_set() {
    let mut doc = doc(&fixture("four-items.cre"));
    let refused = doc.set(Place::Header, "itemsCount", &Value::Int(9)).unwrap_err();
    assert_eq!(refused.code, Code::ReadOnly);
    let refused = doc
        .set(Place::Header, "signature", &Value::Chars(b"XXXX".to_vec()))
        .unwrap_err();
    assert_eq!(refused.code, Code::ReadOnly);
    doc.set(
        Place::Record(Section::Items, 0),
        "item",
        &Value::Chars(b"plat02".to_vec()),
    )
    .unwrap();
    assert_eq!(item(&doc, 0), b"plat02");
}
