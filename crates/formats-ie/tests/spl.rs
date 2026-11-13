//! SPL v1 fixtures built from byte offsets, independently of the generated tables.
use formats_ie::diagnostic::Code;
use formats_ie::itm::Value;
use formats_ie::spl::{self, Owner, Place, SectionState};
use formats_ie::store::{Op, Store};
use std::collections::BTreeMap;

fn spell() -> Vec<u8> {
    let effects = 0x72 + 2 * 0x28;
    let mut bytes = vec![0; effects + 4 * 0x30];
    bytes[..8].copy_from_slice(b"SPL V1  ");
    bytes[0x34..0x38].copy_from_slice(&6_u32.to_le_bytes());
    bytes[0x64..0x68].copy_from_slice(&0x72_u32.to_le_bytes());
    bytes[0x68..0x6a].copy_from_slice(&2_u16.to_le_bytes());
    bytes[0x6a..0x6e].copy_from_slice(&(effects as u32).to_le_bytes());
    bytes[0x70..0x72].copy_from_slice(&1_u16.to_le_bytes());
    for (i, (start, count)) in [(1_u16, 1_u16), (2, 2)].into_iter().enumerate() {
        let at = 0x72 + i * 0x28;
        bytes[at] = 1;
        bytes[at + 0x1e..at + 0x20].copy_from_slice(&count.to_le_bytes());
        bytes[at + 0x20..at + 0x22].copy_from_slice(&start.to_le_bytes());
    }
    for i in 0..4 {
        bytes[effects + i * 0x30] = 10 + i as u8;
    }
    bytes
}

#[test]
fn spl_opens_with_its_own_layout_and_round_trips() {
    let bytes = spell();
    let mut store = Store::new();
    let (handle, diagnostics) = store.open("spl", &bytes).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(store.get(handle, 0, 0, "level").unwrap(), Value::Int(6));
    assert_eq!(store.get(handle, 1, 1, "featureBlocksCount").unwrap(), Value::Int(2));
    assert_eq!(store.get(handle, 2, 3, "opcode").unwrap(), Value::Int(13));
    assert_eq!(store.write(handle).unwrap(), bytes);
    store.op(handle, &Op::Add { section: 1 }).unwrap();
    assert_eq!(store.get(handle, 1, 2, "featureBlocksCount").unwrap(), Value::Int(0));
    store.undo(handle).unwrap();
    assert_eq!(store.write(handle).unwrap(), bytes);
}

fn opcodes(doc: &spl::Doc) -> Vec<i64> {
    let SectionState::Readable { count, .. } = doc.effects() else {
        panic!("unreadable effects")
    };
    (0..count)
        .map(|i| {
            let Ok(Value::Int(value)) = doc.get(Place::Effect(i), "opcode") else {
                panic!("opcode is not an integer");
            };
            value
        })
        .collect()
}

#[test]
fn ability_operations_move_the_owned_effects() {
    let (mut doc, _) = spl::decode(&spell()).unwrap();
    doc.move_ability(0, 1).unwrap();
    assert_eq!(opcodes(&doc), [10, 12, 13, 11]);
    assert_eq!(
        doc.effect_ranges(),
        [
            (Owner::Equipping, 0, 1),
            (Owner::Ability(0), 1, 2),
            (Owner::Ability(1), 3, 1)
        ]
    );
    doc.duplicate_ability(0).unwrap();
    assert_eq!(opcodes(&doc), [10, 12, 13, 12, 13, 11]);
    doc.remove_ability(1).unwrap();
    assert_eq!(opcodes(&doc), [10, 12, 13, 11]);
    doc.insert_ability(1).unwrap();
    assert_eq!(doc.effect_ranges()[2], (Owner::Ability(1), 3, 0));
    let encoded = doc.encode().unwrap();
    assert_eq!(spl::decode(&encoded).unwrap().0.encode().unwrap(), encoded);
}

#[test]
fn effect_operations_preserve_the_other_owners() {
    let (mut doc, _) = spl::decode(&spell()).unwrap();
    doc.add_effect(Owner::Equipping).unwrap();
    assert_eq!(opcodes(&doc), [10, 0, 11, 12, 13]);
    doc.insert_effect(Owner::Ability(1), 1).unwrap();
    assert_eq!(opcodes(&doc), [10, 0, 11, 12, 0, 13]);
    doc.duplicate_effect(3).unwrap();
    doc.move_effect(4, 6).unwrap();
    assert_eq!(opcodes(&doc), [10, 0, 11, 12, 0, 13, 12]);
    doc.remove_effect(4).unwrap();
    assert_eq!(
        doc.effect_ranges(),
        [
            (Owner::Equipping, 0, 2),
            (Owner::Ability(0), 2, 1),
            (Owner::Ability(1), 3, 3)
        ]
    );
    let before = doc.clone();
    assert!(doc.move_effect(0, 2).is_err());
    assert_eq!(doc, before);
}

#[test]
fn damaged_ranges_remain_writable_but_truncated_sections_do_not() {
    let mut bytes = spell();
    bytes[0x70..0x72].copy_from_slice(&u16::MAX.to_le_bytes());
    let (mut doc, findings) = spl::decode(&bytes).unwrap();
    assert!(findings.iter().any(|d| d.code == Code::EffectRangeOutsideList));
    doc.set(Place::Header, "level", &Value::Int(7)).unwrap();
    let mut expected = bytes.clone();
    expected[0x34] = 7;
    assert_eq!(doc.encode().unwrap(), expected);

    bytes.truncate(0x72 + 2 * 0x28 + 24);
    let (mut doc, findings) = spl::decode(&bytes).unwrap();
    assert!(findings.iter().any(|d| d.code == Code::EffectsMisaligned));
    assert_eq!(doc.effects(), SectionState::Unreadable);
    doc.set(Place::Header, "level", &Value::Int(7)).unwrap();
    assert!(doc.encode().is_err());
    assert!(doc.add_effect(Owner::Equipping).is_err());
}

#[test]
fn create_and_validation_use_spl_fields_and_identity() {
    let header = BTreeMap::from([("level".to_owned(), Value::Int(4))]);
    let bytes = spl::create(&[vec![header], vec![], vec![]]).unwrap();
    assert_eq!(&bytes[..8], b"SPL V1  ");
    assert_eq!(bytes.len(), 0x72);
    let (mut doc, _) = spl::decode(&bytes).unwrap();
    assert_eq!(doc.get(Place::Header, "level").unwrap(), Value::Int(4));
    assert!(doc.set(Place::Header, "extendedHeadersCount", &Value::Int(9)).is_err());
    assert!(spl::decode(&bytes[..0x71]).is_err());
    let mut wrong = bytes.clone();
    wrong[0] = b'I';
    assert!(spl::decode(&wrong).is_err());
    let mut invalid = spell();
    invalid[0x72] = 255;
    let (invalid, _) = spl::decode(&invalid).unwrap();
    assert!(!invalid.validate().is_empty());
    assert!(spl::create(&[vec![], vec![], vec![]]).is_err());
}

#[test]
fn replacement_keeps_spl_identity_and_journal() {
    let mut store = Store::new();
    let original = spell();
    let (handle, _) = store.open("spl", &original).unwrap();
    let replacement = spl::create(&[]).unwrap();
    store.replace_bytes(handle, &replacement).unwrap();
    assert_eq!(store.write(handle).unwrap(), replacement);
    store.undo(handle).unwrap();
    assert_eq!(store.write(handle).unwrap(), original);
    store.redo(handle).unwrap();
    assert_eq!(store.write(handle).unwrap(), replacement);
    let itm = formats_ie::itm::create(&[]).unwrap();
    assert!(store.replace_bytes(handle, &itm).is_err());
    assert_eq!(store.write(handle).unwrap(), replacement);
}
