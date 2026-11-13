//! Creature records, slot relinking and memorization ownership through the journal boundary.
use formats_ie::diagnostic::Code;
use formats_ie::record::Value;
use formats_ie::store::{Op, Store, formats};

const CRE: &[u8] = include_bytes!("fixtures/four-items.cre");

#[test]
fn packed_parts_preserve_the_neighbor_and_refuse_values_that_do_not_fit() {
    let mut bytes = CRE.to_vec();
    bytes[0x6e] = 0b1101_0110;
    let mut store = Store::new();
    let h = store.open("cre", &bytes).unwrap().0;
    assert_eq!(store.get(h, 0, 0, "proficiency1Active").unwrap(), Value::Int(6));
    assert_eq!(store.get(h, 0, 0, "proficiency1Original").unwrap(), Value::Int(2));
    store.set(h, 0, 0, "proficiency1Active", &Value::Int(1)).unwrap();
    assert_eq!(store.bytes(h).unwrap()[0x6e], 0b1101_0001);
    assert_eq!(store.write(h).unwrap()[0x6e], 0b0001_0001);
    assert!(store.set(h, 0, 0, "proficiency1Original", &Value::Int(8)).is_err());
    assert_eq!(store.bytes(h).unwrap()[0x6e], 0b1101_0001);
    store.undo(h).unwrap();
    assert_eq!(store.bytes(h).unwrap(), bytes);
}

fn open(store: &mut Store) -> u32 {
    match store.open("cre", CRE) {
        Ok((handle, _)) => handle,
        Err(error) => panic!("fixture refused: {error}"),
    }
}

#[test]
fn creature_sections_slots_and_exact_undo_cross_the_boundary() {
    let info = formats().into_iter().find(|f| f.id == "cre").unwrap();
    assert_eq!(info.sections.len(), 7);
    let mut store = Store::new();
    let h = open(&mut store);
    assert_eq!(store.bytes(h).unwrap(), CRE);
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(1));
    store.set(h, 6, 9, "value", &Value::Int(-1)).unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(-1));
    store.undo(h).unwrap();
    assert_eq!(store.bytes(h).unwrap(), CRE);
    store.redo(h).unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(-1));
}

#[test]
fn item_insert_duplicate_reorder_and_remove_relink_slots() {
    let mut store = Store::new();
    let h = open(&mut store);
    store.op(h, &Op::Insert { section: 5, at: 1 }).unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(2));
    store.op(h, &Op::Duplicate { section: 5, index: 2 }).unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(2));
    store
        .op(
            h,
            &Op::Reorder {
                section: 5,
                index: 2,
                to: 3,
            },
        )
        .unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(3));
    store.op(h, &Op::Remove { section: 5, index: 3 }).unwrap();
    assert_eq!(store.get(h, 6, 9, "value").unwrap(), Value::Int(-1));
    store.write(h).unwrap();
}

#[test]
fn memorization_owner_duplication_copies_its_slice_and_reorder_keeps_physical_order() {
    let mut store = Store::new();
    let h = open(&mut store);
    store.op(h, &Op::Add { section: 2 }).unwrap();
    store
        .op(
            h,
            &Op::AddChild {
                owner_section: 2,
                owner_index: 0,
                section: 3,
            },
        )
        .unwrap();
    store.set(h, 3, 0, "spell", &Value::Chars(b"SPWI101".to_vec())).unwrap();
    store.op(h, &Op::Duplicate { section: 2, index: 0 }).unwrap();
    assert_eq!(store.get(h, 3, 1, "spell").unwrap(), Value::Chars(b"SPWI101".to_vec()));
    store
        .op(
            h,
            &Op::Reorder {
                section: 2,
                index: 0,
                to: 1,
            },
        )
        .unwrap();
    assert_eq!(store.get(h, 2, 0, "firstMemorizedSpellIndex").unwrap(), Value::Int(1));
    assert_eq!(store.get(h, 2, 1, "firstMemorizedSpellIndex").unwrap(), Value::Int(0));
    store.op(h, &Op::Remove { section: 2, index: 0 }).unwrap();
    assert_eq!(store.get(h, 2, 0, "firstMemorizedSpellIndex").unwrap(), Value::Int(0));
    assert_eq!(store.get(h, 2, 0, "memorizedSpellCount").unwrap(), Value::Int(1));
}

#[test]
fn empty_sections_past_eof_report_a_warning_and_keep_readable_fields_available() {
    let mut bytes = CRE.to_vec();
    bytes[0x2b0..0x2b4].copy_from_slice(&0x3984u32.to_le_bytes());
    let mut store = Store::new();
    let (h, diagnostics) = store.open("cre", &bytes).unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.code == Code::EmptySectionOffsetOutsideFile)
    );
    store.set(h, 5, 0, "quantity1", &Value::Int(7)).unwrap();
    store.write(h).unwrap();
}

#[test]
fn unreadable_records_preserve_input_and_refuse_saving_after_a_readable_edit() {
    let mut bytes = CRE.to_vec();
    bytes[0x2c0..0x2c4].copy_from_slice(&40u32.to_le_bytes());
    let mut store = Store::new();
    let (h, diagnostics) = store.open("cre", &bytes).unwrap();
    assert!(diagnostics.iter().any(|d| d.code == Code::SectionOutsideFile));
    assert!(!store.layout(h).unwrap().structure_editable);
    store.set(h, 0, 0, "goldCarried", &Value::Int(7)).unwrap();
    assert!(store.write(h).is_err());
    store.undo(h).unwrap();
    assert_eq!(store.bytes(h).unwrap(), bytes);
}

#[test]
fn child_reorder_cannot_cross_owners_and_refusal_keeps_the_journal() {
    let mut store = Store::new();
    let h = open(&mut store);
    for owner_index in 0..2 {
        store.op(h, &Op::Add { section: 2 }).unwrap();
        store
            .op(
                h,
                &Op::AddChild {
                    owner_section: 2,
                    owner_index,
                    section: 3,
                },
            )
            .unwrap();
    }
    let before = store.bytes(h).unwrap().to_vec();
    let journal = store.journal(h).unwrap();
    assert!(
        store
            .op(
                h,
                &Op::Reorder {
                    section: 3,
                    index: 0,
                    to: 1
                }
            )
            .is_err()
    );
    assert_eq!(store.bytes(h).unwrap(), before);
    assert_eq!(store.journal(h).unwrap(), journal);
}

#[test]
fn an_empty_owner_inside_another_range_appends_outside_it() {
    use std::collections::BTreeMap;
    let mut rows = vec![Vec::<BTreeMap<String, Value>>::new(); 7];
    rows[0].push(BTreeMap::new());
    rows[2] = vec![
        BTreeMap::from([("memorizedSpellCount".into(), Value::Int(2))]),
        BTreeMap::from([("firstMemorizedSpellIndex".into(), Value::Int(1))]),
    ];
    rows[3] = vec![BTreeMap::new(); 2];
    rows[6] = vec![BTreeMap::from([("value".into(), Value::Int(-1))]); 40];
    let bytes = formats_ie::cre::create(&rows).unwrap();
    let mut store = Store::new();
    let h = store.open("cre", &bytes).unwrap().0;
    assert_eq!(
        store
            .op(
                h,
                &Op::AddChild {
                    owner_section: 2,
                    owner_index: 1,
                    section: 3
                }
            )
            .unwrap(),
        Some(2)
    );
    assert_eq!(store.get(h, 2, 1, "firstMemorizedSpellIndex").unwrap(), Value::Int(2));
    assert!(
        store
            .validate(h)
            .unwrap()
            .iter()
            .all(|d| d.code != Code::MemorizationPartition)
    );
}

#[test]
fn damaged_memorization_count_can_be_clamped_without_rewriting_other_fields() {
    let mut store = Store::new();
    let h = open(&mut store);
    store.op(h, &Op::Add { section: 2 }).unwrap();
    store
        .op(
            h,
            &Op::AddChild {
                owner_section: 2,
                owner_index: 0,
                section: 3,
            },
        )
        .unwrap();
    let mut bytes = store.write(h).unwrap();
    let offset = u32::from_le_bytes(bytes[0x2a8..0x2ac].try_into().unwrap()) as usize;
    bytes[offset + 12..offset + 16].copy_from_slice(&400u32.to_le_bytes());
    let (damaged, diagnostics) = store.open("cre", &bytes).unwrap();
    assert!(diagnostics.iter().any(|d| d.code == Code::MemorizationPartition));
    store.set(damaged, 0, 0, "goldCarried", &Value::Int(7)).unwrap();
    assert!(store.write(damaged).is_ok());
    assert!(store.set(damaged, 2, 0, "memorizedSpellCount", &Value::Int(2)).is_err());
    store.set(damaged, 2, 0, "memorizedSpellCount", &Value::Int(1)).unwrap();
    assert!(
        store
            .validate(damaged)
            .unwrap()
            .iter()
            .all(|d| d.code != Code::MemorizationPartition)
    );
}

#[test]
fn v2_effects_use_the_same_fields_as_standalone_effects() {
    use std::collections::BTreeMap;
    let mut rows = vec![Vec::<BTreeMap<String, Value>>::new(); 7];
    rows[0].push(BTreeMap::from([("effStructureVersion".into(), Value::Int(1))]));
    rows[4].push(BTreeMap::from([("opcode".into(), Value::Int(42))]));
    rows[6] = vec![BTreeMap::from([("value".into(), Value::Int(-1))]); 40];
    let bytes = formats_ie::cre::create(&rows).unwrap();
    let mut store = Store::new();
    let h = store.open("cre", &bytes).unwrap().0;
    assert_eq!(store.layout(h).unwrap().sections[4].info.record_size, 264);
    assert_eq!(store.get(h, 4, 0, "opcode").unwrap(), Value::Int(42));
    assert!(store.set(h, 0, 0, "effStructureVersion", &Value::Int(0)).is_err());
    store.op(h, &Op::Duplicate { section: 4, index: 0 }).unwrap();
    assert_eq!(store.get(h, 4, 1, "opcode").unwrap(), Value::Int(42));
}
