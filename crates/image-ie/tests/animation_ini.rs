use image_ie::animation_ini::{Declaration, read};

#[test]
fn reads_only_declared_values_and_preserves_unknown_data() {
    let doc = read(b"[general]\nanimation_type=0Xa000 trailing\nnew_palette=green\n[monster_layered]\nresref=mTan\narmor_max_code=4cats\nfalse_color=\npath_smooth=0\nresref_weapon1=AX\nunknown=keep\n");
    assert_eq!(doc.animation_type, Some(0xa000));
    assert_eq!(doc.resref.as_deref(), Some("MTAN"));
    assert_eq!(doc.armor_max, Some(4));
    assert_eq!(doc.false_color, Some(true));
    assert_eq!(doc.path_smooth, Some(false));
    assert_eq!(doc.split_bams, None);
    assert_eq!(doc.weapon_overlays, ["A"]);
    assert_eq!(doc.new_palette.as_deref(), Some("GREEN"));
    assert_eq!(doc.document.value("monster_layered", "unknown"), Some("keep"));
}

#[test]
fn separates_layered_spell_type_and_absence() {
    let spell = read(b"[general]\nanimation_type=2000\n[monster_layered]\n");
    assert_eq!(spell.family(), Some("monster_layered_spell"));
    let empty = read(b"[general]\n[sounds]\n");
    assert_eq!(empty.family(), None);
    assert_eq!(empty.resref, None);
}

#[test]
fn writes_supplied_keys_in_stable_order() {
    let declaration = Declaration {
        section: "monster".into(),
        resref: "MXYZ".into(),
        animation_type: Some(0xa000),
        split_bams: Some(false),
        ..Declaration::default()
    };
    assert_eq!(
        declaration.write(),
        "[general]\nanimation_type=a000\n\n[monster]\nresref=MXYZ\nsplit_bams=0\n"
    );
}
