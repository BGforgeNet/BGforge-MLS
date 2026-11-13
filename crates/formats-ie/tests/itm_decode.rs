//! Decode and field access over hand-built ITM files. The offsets here are IESDP's ITM v1 layout, written
//! independently of the generated tables, so a table that drifts from the format fails these tests.

use formats_ie::diagnostic::{Code, Diagnostic, SectionId, Severity};
use formats_ie::itm::{Doc, Place, Refused, SectionState, Value, decode};

const HEADER_SIZE: usize = 0x72;
const ABILITY_SIZE: usize = 0x38;
const EFFECT_SIZE: usize = 0x30;

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes
        .get_mut(at..at + value.len())
        .into_iter()
        .for_each(|target| target.copy_from_slice(value));
}

/// An ITM with one ability per `(index, count)` effect range, then `effects` effects whose opcodes are 100, 101, ...
fn itm(ranges: &[(u16, u16)], effects: u16) -> Vec<u8> {
    let effects_at = HEADER_SIZE + ranges.len() * ABILITY_SIZE;
    let mut bytes = vec![0; effects_at + usize::from(effects) * EFFECT_SIZE];
    put(&mut bytes, 0, b"ITM V1  ");
    put(&mut bytes, 0x64, &(HEADER_SIZE as u32).to_le_bytes());
    put(&mut bytes, 0x68, &(ranges.len() as u16).to_le_bytes());
    put(&mut bytes, 0x6a, &(effects_at as u32).to_le_bytes());
    for (i, &(index, count)) in ranges.iter().enumerate() {
        let at = HEADER_SIZE + i * ABILITY_SIZE;
        put(&mut bytes, at + 0x1e, &count.to_le_bytes());
        put(&mut bytes, at + 0x20, &index.to_le_bytes());
    }
    for i in 0..effects {
        put(
            &mut bytes,
            effects_at + usize::from(i) * EFFECT_SIZE,
            &(100 + i).to_le_bytes(),
        );
    }
    bytes
}

fn codes(diagnostics: &[Diagnostic]) -> Vec<Code> {
    diagnostics.iter().map(|d| d.code).collect()
}

fn clean(bytes: &[u8]) -> Doc {
    match decode(bytes) {
        Ok((doc, diagnostics)) => {
            assert_eq!(diagnostics, vec![]);
            doc
        }
        Err(refused) => panic!("refused: {refused}"),
    }
}

#[test]
fn a_header_only_file_decodes_with_no_diagnostic() {
    let doc = clean(&itm(&[], 0));
    assert_eq!(doc.abilities(), SectionState::Readable { offset: 0x72, count: 0 });
    assert_eq!(doc.effects(), SectionState::Readable { offset: 0x72, count: 0 });
    assert!(doc.structure_editable());
}

#[test]
fn abilities_and_effects_are_addressed_by_index() {
    let doc = clean(&itm(&[(0, 2), (2, 1)], 3));
    assert_eq!(doc.abilities(), SectionState::Readable { offset: 0x72, count: 2 });
    assert_eq!(
        doc.effects(),
        SectionState::Readable {
            offset: 0x72 + 2 * 0x38,
            count: 3
        }
    );
    assert_eq!(doc.get(Place::Ability(1), "featureBlockIndex"), Ok(Value::Int(2)));
    assert_eq!(doc.get(Place::Ability(1), "featureBlockCount"), Ok(Value::Int(1)));
    assert_eq!(doc.get(Place::Effect(2), "opcode"), Ok(Value::Int(102)));
    assert_eq!(
        doc.get(Place::Effect(3), "opcode").map_err(|d| d.code),
        Err(Code::IndexOutOfRange)
    );
    assert_eq!(
        doc.get(Place::Header, "noSuchField").map_err(|d| d.code),
        Err(Code::UnknownField)
    );
}

#[test]
fn abilities_past_the_end_are_reported_and_the_doc_still_returned() {
    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0x68, &2u16.to_le_bytes());
    let (doc, diagnostics) = decode(&bytes).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::SectionOutsideFile]);
    assert_eq!(diagnostics[0].path.map(|p| p.section), Some(SectionId::Abilities));
    assert_eq!(doc.abilities(), SectionState::Unreadable);
    assert!(!doc.structure_editable());
    assert_eq!(
        doc.get(Place::Ability(0), "range").map_err(|d| d.code),
        Err(Code::SectionUnreadable)
    );
    assert_eq!(doc.get(Place::Header, "price"), Ok(Value::Int(0)));
}

#[test]
fn an_empty_section_offset_past_the_end_is_a_warning_and_stays_readable() {
    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0x64, &0x500u32.to_le_bytes());
    let (doc, diagnostics) = decode(&bytes).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::EmptySectionOffsetOutsideFile]);
    assert_eq!(diagnostics[0].severity, Severity::Warning);
    assert_eq!(
        doc.abilities(),
        SectionState::Readable {
            offset: 0x500,
            count: 0
        }
    );
    assert!(doc.structure_editable());
}

#[test]
fn a_partial_effect_record_makes_the_effects_misaligned() {
    let mut bytes = itm(&[], 1);
    bytes.extend([0; 17]);
    let (doc, diagnostics) = decode(&bytes).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::EffectsMisaligned]);
    assert_eq!(doc.effects(), SectionState::Unreadable);
}

#[test]
fn an_effects_offset_past_the_end_is_outside_the_file() {
    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0x6a, &0x100u32.to_le_bytes());
    let (doc, diagnostics) = decode(&bytes).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::SectionOutsideFile]);
    assert_eq!(diagnostics[0].path.map(|p| p.section), Some(SectionId::Effects));
    assert_eq!(doc.effects(), SectionState::Unreadable);
}

#[test]
fn an_effect_range_past_the_list_is_reported_for_its_owner() {
    let (_, diagnostics) = decode(&itm(&[(0, 1), (2, 5)], 3)).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::EffectRangeOutsideList]);
    let path = diagnostics[0].path.unwrap();
    assert_eq!((path.section, path.index), (SectionId::Abilities, Some(1)));

    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0x70, &1u16.to_le_bytes());
    let (_, diagnostics) = decode(&bytes).unwrap();
    assert_eq!(codes(&diagnostics), vec![Code::EffectRangeOutsideList]);
    assert_eq!(diagnostics[0].path.map(|p| p.section), Some(SectionId::Header));
}

#[test]
fn only_a_wrong_signature_version_or_short_header_is_refused() {
    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0, b"SPL ");
    assert_eq!(
        decode(&bytes),
        Err(Refused::Signature {
            expected: b"ITM ",
            found: b"SPL ".to_vec()
        })
    );

    let mut bytes = itm(&[], 0);
    put(&mut bytes, 4, b"V1.1");
    assert_eq!(
        decode(&bytes),
        Err(Refused::Version {
            expected: b"V1  ",
            found: b"V1.1".to_vec()
        })
    );

    let bytes = itm(&[], 0);
    assert_eq!(
        decode(&bytes[..0x71]),
        Err(Refused::TooShort {
            format: "ITM",
            len: 0x71,
            need: 0x72
        })
    );
}

#[test]
fn a_data_field_is_set_in_place() {
    let mut doc = clean(&itm(&[(0, 1)], 1));
    doc.set(Place::Header, "price", &Value::Int(500)).unwrap();
    assert_eq!(doc.bytes()[0x34..0x38], 500u32.to_le_bytes());
    doc.set(Place::Ability(0), "thac0Bonus", &Value::Int(-5)).unwrap();
    assert_eq!(doc.get(Place::Ability(0), "thac0Bonus"), Ok(Value::Int(-5)));
    doc.set(Place::Effect(0), "parameter1", &Value::Int(0xffff_ffff))
        .unwrap();
    assert_eq!(doc.get(Place::Effect(0), "parameter1"), Ok(Value::Int(0xffff_ffff)));
    doc.set(Place::Header, "usabilityFlags", &Value::Ints(vec![1, 2, 3, 4]))
        .unwrap();
    assert_eq!(doc.bytes()[0x1e..0x22], [1, 2, 3, 4]);
}

#[test]
fn a_resref_is_set_nul_padded_and_cleared_by_an_empty_value() {
    let mut doc = clean(&itm(&[], 0));
    doc.set(Place::Header, "inventoryIcon", &Value::Chars(b"ISW1H01".to_vec()))
        .unwrap();
    assert_eq!(&doc.bytes()[0x3a..0x42], b"ISW1H01\0");
    assert_eq!(
        doc.get(Place::Header, "inventoryIcon"),
        Ok(Value::Chars(b"ISW1H01".to_vec()))
    );
    doc.set(Place::Header, "inventoryIcon", &Value::Chars(vec![])).unwrap();
    assert_eq!(doc.bytes()[0x3a..0x42], [0; 8]);
}

#[test]
fn a_resref_is_read_as_bytes_up_to_the_first_nul() {
    let mut bytes = itm(&[], 0);
    put(&mut bytes, 0x3a, b"AB\x01C\0XYZ");
    let doc = clean(&bytes);
    assert_eq!(
        doc.get(Place::Header, "inventoryIcon"),
        Ok(Value::Chars(b"AB\x01C".to_vec()))
    );
}

#[test]
fn a_refused_set_names_why_and_changes_nothing() {
    let mut doc = clean(&itm(&[(0, 1)], 1));
    let before = doc.bytes().to_vec();
    let refusals = [
        (Place::Header, "extendedHeadersCount", Value::Int(1), Code::ReadOnly),
        (
            Place::Header,
            "signature",
            Value::Chars(b"SPL ".to_vec()),
            Code::ReadOnly,
        ),
        (Place::Ability(0), "featureBlockIndex", Value::Int(0), Code::ReadOnly),
        (Place::Header, "minStrengthBonus", Value::Int(256), Code::OutOfRange),
        (Place::Header, "minStrengthBonus", Value::Int(-1), Code::OutOfRange),
        (Place::Effect(0), "parameter1", Value::Int(-1), Code::OutOfRange),
        (
            Place::Header,
            "usabilityFlags",
            Value::Ints(vec![1, 2, 256, 4]),
            Code::OutOfRange,
        ),
        (
            Place::Header,
            "usabilityFlags",
            Value::Ints(vec![1, 2, 3]),
            Code::WrongKind,
        ),
        (Place::Header, "price", Value::Chars(b"1".to_vec()), Code::WrongKind),
        (
            Place::Header,
            "inventoryIcon",
            Value::Chars(b"SW1 H01".to_vec()),
            Code::Charset,
        ),
        (
            Place::Header,
            "inventoryIcon",
            Value::Chars(b"ISW1H01AB".to_vec()),
            Code::Charset,
        ),
        (Place::Ability(1), "range", Value::Int(1), Code::IndexOutOfRange),
    ];
    for (place, name, value, code) in refusals {
        let refused = doc.set(place, name, &value).unwrap_err();
        assert_eq!(refused.code, code, "{name} = {value:?}: {refused}");
        assert_eq!(doc.bytes(), before.as_slice(), "{name} = {value:?} changed the bytes");
    }
}
