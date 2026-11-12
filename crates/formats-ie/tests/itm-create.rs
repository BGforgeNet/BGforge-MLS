use std::collections::BTreeMap;

use formats_ie::itm::{self, Place, Value};

#[test]
fn creates_empty_item_and_restores_raw_fields_without_normalizing_effect_ownership() {
    let empty = itm::create(&[]).unwrap();
    let (mut doc, diagnostics) = itm::decode(&empty).unwrap();
    assert!(diagnostics.is_empty());
    assert_eq!(empty.len(), 0x72);
    doc.insert_ability(0).unwrap();
    assert_eq!(doc.get(Place::Ability(0), "featureBlockCount").unwrap(), Value::Int(0));

    let header = BTreeMap::from([
        ("price".to_owned(), Value::Int(42)),
        ("inventoryIcon".to_owned(), Value::Chars(vec![0x61, 0, 0xff])),
        ("extendedHeadersOffset".to_owned(), Value::Int(99999)),
        ("featureBlocksCount".to_owned(), Value::Int(1)),
    ]);
    let ability = BTreeMap::from([
        ("featureBlockIndex".to_owned(), Value::Int(0)),
        ("featureBlockCount".to_owned(), Value::Int(1)),
    ]);
    let effect = BTreeMap::from([("opcode".to_owned(), Value::Int(12))]);
    let bytes = itm::create(&[vec![header], vec![ability], vec![effect]]).unwrap();
    let (restored, _) = itm::decode(&bytes).unwrap();
    assert_eq!(restored.get(Place::Header, "price").unwrap(), Value::Int(42));
    assert_eq!(
        restored.get(Place::Header, "extendedHeadersOffset").unwrap(),
        Value::Int(0x72)
    );
    assert_eq!(&bytes[0x3a..0x42], &[0x61, 0, 0xff, 0, 0, 0, 0, 0]);
    assert_eq!(
        restored.get(Place::Ability(0), "featureBlockIndex").unwrap(),
        Value::Int(0)
    );
    assert_eq!(restored.encode().unwrap(), bytes);
}

#[test]
fn refuses_unknown_fields_wrong_shapes_and_values_outside_wire_width() {
    for (name, value) in [
        ("unknown", Value::Int(1)),
        ("price", Value::Chars(vec![])),
        ("price", Value::Int(-1)),
        ("inventoryIcon", Value::Chars(vec![0; 9])),
        ("signature", Value::Chars(b"CRE ".to_vec())),
    ] {
        let result = itm::create(&[vec![BTreeMap::from([(name.to_owned(), value)])], vec![], vec![]]);
        assert!(result.is_err(), "{name}");
    }
    assert!(itm::create(&[vec![]]).is_err());
}
