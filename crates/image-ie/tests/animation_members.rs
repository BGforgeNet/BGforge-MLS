use image_ie::animation_index::Layout;
use image_ie::{
    animation_index::build_index,
    animation_members::{scheme_members, set_members},
};
use std::collections::BTreeSet;

#[test]
fn partial_quadrants_keep_part_order_and_eastern_companions() {
    let files = BTreeSet::from(["MTANG12", "MTANG14E"]);
    let members = scheme_members(Layout::Quadrant, Some("MTAN"), &|name| files.contains(name), None);
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].resref, "MTANG12");
    assert_eq!(members[0].parts, ["MTANG12", "MTANG14E"]);
}

#[test]
fn excludes_neighbouring_quadrants_and_prefers_action_names_over_cycle_aliases() {
    let files = BTreeSet::from(["MTANG11", "MTANG1", "MTANWK"]);
    let members = scheme_members(
        Layout::ActionsOrCycles,
        Some("MTAN"),
        &|name| files.contains(name),
        None,
    );
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].resref, "MTANWK");
    assert_eq!(members[0].name, "Walk");
}

#[test]
fn mixed_quartered_band_files_keep_their_authoritative_band() {
    let files = BTreeSet::from(["MDEMG11", "MDEMG12", "MDEMG111", "MDEMG121"]);
    let members = scheme_members(Layout::Mixed, Some("MDEM"), &|name| files.contains(name), None);
    assert_eq!(
        members.iter().map(|m| m.own_band).collect::<Vec<_>>(),
        [Some(1), Some(0)]
    );
    assert_eq!(members[1].parts, ["MDEMG111", "MDEMG121"]);
}

#[test]
fn character_aliases_resolve_per_file_and_keep_paperdolls_separate() {
    let inis = [(
        "6000",
        Some(
            b"[character]\nresref=CHMT\nresref_armor_base=B\nresref_armor_specific=T\nresref_paperdoll=CHMC\n"
                .as_slice(),
        ),
    )];
    let sets = build_index(b"0x6000 CODE\n", b"", &inis, None);
    let files = BTreeSet::from(["CHMB1G1", "CHMB1G1E", "CHMT1A1", "CHMC1INV"]);
    let members = set_members(&sets[0], 1, &|name| files.contains(name));
    assert_eq!(
        members.iter().map(|m| m.resref.as_str()).collect::<Vec<_>>(),
        ["CHMB1G1", "CHMT1A1", "CHMC1INV"]
    );
    assert_eq!(members[0].parts, ["CHMB1G1", "CHMB1G1E"]);
    assert_eq!(members[2].label, "Inventory");
}
