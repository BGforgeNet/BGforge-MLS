//! Public record layouts support field lookup without decoding a document.

use formats_ie::table::{Int, Kind, Struct};
use formats_ie::{are, cre, eff, ie_common, itm, spl, sto};

fn field(layout: &'static Struct, name: &str, expected: (usize, Kind)) {
    assert_eq!(
        layout.field(name).map(|f| (f.offset, f.kind)),
        Some(expected),
        "{}.{name}",
        layout.name
    );
}

#[test]
fn creature_record_layouts_expose_field_offsets_and_kinds() {
    field(cre::header_layout(), "longName", (8, Kind::Int(Int::I32)));
    field(cre::known_spell_layout(), "spellType", (10, Kind::Int(Int::U16)));
    field(cre::spell_mem_info_layout(), "numMemorizable", (2, Kind::Int(Int::U16)));
    field(
        cre::memorized_spell_layout(),
        "memorizedFlags",
        (8, Kind::Int(Int::U32)),
    );
    field(cre::item_layout(), "expirationTime", (8, Kind::Int(Int::U16)));
    field(
        cre::effect_layout(cre::EffectVersion::V1),
        "opcode",
        (0, Kind::Int(Int::U16)),
    );
    field(
        cre::effect_layout(cre::EffectVersion::V2),
        "opcode",
        (8, Kind::Int(Int::U32)),
    );
}

#[test]
fn area_record_layouts_expose_field_offsets_and_kinds() {
    field(are::header_layout(), "wed", (8, Kind::Chars(8)));
    field(are::container_layout(), "x", (32, Kind::Int(Int::U16)));
    field(are::item_layout(), "quantity1", (10, Kind::Int(Int::U16)));
}

#[test]
fn item_record_layouts_expose_field_offsets_and_kinds() {
    field(itm::header_layout(), "replacement", (16, Kind::Chars(8)));
    field(itm::ability_layout(), "location", (2, Kind::Int(Int::U8)));
    field(itm::effect_layout(), "target", (2, Kind::Int(Int::U8)));
}

#[test]
fn spell_record_layouts_expose_field_offsets_and_kinds() {
    field(spl::header_layout(), "completionSound", (16, Kind::Chars(8)));
    field(spl::ability_layout(), "location", (2, Kind::Int(Int::U16)));
    field(spl::effect_layout(), "target", (2, Kind::Int(Int::U8)));
}

#[test]
fn effect_file_record_layouts_expose_field_offsets_and_kinds() {
    field(eff::header_layout(), "signature", (0, Kind::Chars(4)));
    field(eff::effect_layout(), "opcode", (8, Kind::Int(Int::U32)));
}

#[test]
fn store_record_layouts_expose_field_offsets_and_kinds() {
    field(sto::header_layout(), "type", (8, Kind::Int(Int::U32)));
    field(sto::item_layout(), "charges1", (10, Kind::Int(Int::U16)));
}

#[test]
fn shared_effect_layouts_expose_field_offsets_and_kinds() {
    field(ie_common::effect_v1_layout(), "opcode", (0, Kind::Int(Int::U16)));
    field(ie_common::effect_v2_layout(), "opcode", (8, Kind::Int(Int::U32)));
}
