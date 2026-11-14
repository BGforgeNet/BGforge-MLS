use image_ie::animation_index::{build_index, table_for_flavour};

#[test]
fn unions_ids_and_declarations_and_keeps_unknown_ids() {
    let inis = [("6004", Some(b"[general]\nanimation_type=6000\n[character]\nresref=CHMC\nresref_armor_base=B\nresref_armor_specific=C\narmor_max_code=4\n".as_slice())), ("F123", None)];
    let sets = build_index(b"0x6004 CODE\n0x7777 UNKNOWN\n", b"0x6004 NAME\n", &inis, None);
    assert_eq!(sets.iter().map(|s| s.id).collect::<Vec<_>>(), [0x6004, 0x7777, 0xf123]);
    assert_eq!(
        sets[0].prefix_by_armour,
        [
            (1, "CHMB".into()),
            (2, "CHMB".into()),
            (3, "CHMB".into()),
            (4, "CHMC".into())
        ]
    );
    assert_eq!(sets[0].code, "CODE");
    assert_eq!(sets[0].name, "NAME");
    assert_eq!(sets[0].base_prefix.as_deref(), Some("CHMB"));
    assert_eq!(sets[1].scheme.kind(), "unimplemented");
}

#[test]
fn installed_unknown_declaration_wins_over_a_known_table_row() {
    let table = table_for_flavour("tob").unwrap().unwrap();
    let inis = [("6004", Some(b"[mod_family]\nresref=MOD\n".as_slice()))];
    let sets = build_index(b"0x6004 CODE\n", b"", &inis, Some(&table));
    assert_eq!(sets[0].section.as_deref(), Some("mod_family"));
    assert_eq!(sets[0].layout, None);
    assert_eq!(sets[0].prefix_by_armour, [(1, "MOD".into())]);
    assert!(sets[0].scheme.kind() == "unimplemented");
}

#[test]
fn selects_classic_tables_and_ee_effects_without_inventing_a_game() {
    assert!(table_for_flavour("tob").unwrap().unwrap().len() > table_for_flavour("bgee").unwrap().unwrap().len());
    assert_eq!(table_for_flavour("unknown").unwrap(), None);
}
