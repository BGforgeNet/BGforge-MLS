use formats_ie::diagnostic::Code;
use formats_ie::record::Value;
use formats_ie::store::{Failure, Op, Store, formats};

fn bytes() -> Vec<u8> {
    let mut bytes = vec![0; 272];
    bytes[..8].copy_from_slice(b"EFF V2.0");
    bytes
}

#[test]
fn fixed_effect_fields_and_journal() {
    let mut store = Store::new();
    let original = bytes();
    let (h, _) = store.open("eff", &original).unwrap();
    let info = formats().into_iter().find(|f| f.id == "eff").unwrap();
    assert_eq!(
        info.sections.iter().map(|s| s.record_size).collect::<Vec<_>>(),
        [8, 264]
    );
    store.set(h, 1, 0, "opcode", &Value::Int(42)).unwrap();
    assert_eq!(store.get(h, 1, 0, "opcode"), Ok(Value::Int(42)));
    let written = store.write(h).unwrap();
    assert_eq!(written[16], 42);
    assert_eq!(&written[..16], &original[..16]);
    assert_eq!(&written[17..], &original[17..]);
    store.undo(h).unwrap();
    assert_eq!(store.write(h).unwrap(), original);
    store.redo(h).unwrap();
    assert_eq!(store.write(h).unwrap(), written);
    assert!(store.op(h, &Op::Add { section: 1 }).is_err());
    assert!(
        store
            .set(h, 0, 0, "signature", &Value::Chars(b"TEST".to_vec()))
            .is_err()
    );
    assert!(store.set(h, 1, 1, "opcode", &Value::Int(2)).is_err());
    assert_eq!(store.write(h).unwrap(), written);
}

#[test]
fn truncation_opens_but_refuses_write_and_body_edit() {
    for len in [8, 16, 128, 271] {
        let original = bytes()[..len].to_vec();
        let mut store = Store::new();
        let (h, findings) = store.open("eff", &original).unwrap();
        assert_eq!(findings[0].code, Code::SectionOutsideFile);
        assert!(!store.layout(h).unwrap().structure_editable);
        assert!(matches!(store.write(h), Err(Failure::Refused(_))));
        assert!(store.set(h, 1, 0, "opcode", &Value::Int(2)).is_err());
        assert_eq!(store.bytes(h).unwrap(), original);
    }
    assert!(Store::new().open("eff", b"EFF V2.").is_err());
}

#[test]
fn create_preserves_raw_fields_and_rejects_bad_identity() {
    use std::collections::BTreeMap;
    let rows = vec![
        vec![BTreeMap::from([("signature".into(), Value::Chars(b"EFF ".to_vec()))])],
        vec![BTreeMap::from([(
            "variableName".into(),
            Value::Chars(b"a\0z".to_vec()),
        )])],
    ];
    let bytes = formats_ie::eff::create(&rows).unwrap();
    let mut store = Store::new();
    let (h, _) = store.open("eff", &bytes).unwrap();
    assert_eq!(store.get(h, 1, 0, "variableName"), Ok(Value::Chars(b"a".to_vec())));
    assert_eq!(store.write(h).unwrap(), bytes);
    let mut bad = rows;
    bad[0][0].insert("signature".into(), Value::Chars(b"NOPE".to_vec()));
    assert!(formats_ie::eff::create(&bad).is_err());
}

#[test]
fn trailing_bytes_are_reported_and_preserved_on_edit() {
    let mut original = bytes();
    original.extend_from_slice(&[0, 255, 42]);
    let mut store = Store::new();
    let (h, findings) = store.open("eff", &original).unwrap();
    assert!(findings.iter().any(|d| d.code.as_str() == "trailing-bytes"));
    assert_eq!(store.write(h).unwrap(), original);
    store.set(h, 1, 0, "opcode", &Value::Int(7)).unwrap();
    original[16] = 7;
    assert_eq!(store.write(h).unwrap(), original);
}
