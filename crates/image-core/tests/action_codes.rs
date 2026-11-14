use image_core::animation_set::{
    ActionEntry, ActionId, ActionRef, ActionScheme, DetailFate, decode_action, encode_action,
};

const ENTRIES: &[ActionEntry] = &[
    ActionEntry {
        code: "A1",
        id: ActionId::Attack,
        detail: Some("slash"),
    },
    ActionEntry {
        code: "A2",
        id: ActionId::Attack,
        detail: Some("jab"),
    },
    ActionEntry {
        code: "G1",
        id: ActionId::Ready,
        detail: None,
    },
];

#[test]
fn keeps_unknown_codes_only_in_their_own_scheme() {
    let unknown = decode_action(ENTRIES, ActionScheme::Character, "MOD");
    assert_eq!(unknown.id, ActionId::Unpinned);
    assert_eq!(encode_action(ENTRIES, ActionScheme::Character, &unknown)[0].code, "MOD");
    assert!(encode_action(ENTRIES, ActionScheme::ActionCodes, &unknown).is_empty());
}

#[test]
fn refuses_conflicting_details_and_keeps_the_own_code_first() {
    let action = decode_action(ENTRIES, ActionScheme::Character, "A2");
    let encoded = encode_action(ENTRIES, ActionScheme::Character, &action);
    assert_eq!(encoded.len(), 1);
    assert_eq!(encoded[0].code, "A2");
    let unnamed = ActionRef {
        scheme: ActionScheme::ActionCodes,
        id: ActionId::Attack,
        code: "X".into(),
        detail: None,
    };
    assert!(
        encode_action(ENTRIES, ActionScheme::Character, &unnamed)
            .iter()
            .all(|e| e.detail == DetailFate::Assumed)
    );
}

#[test]
fn does_not_file_a_packed_walk_under_the_ready_code() {
    let action = ActionRef {
        scheme: ActionScheme::Character,
        id: ActionId::Walk,
        code: "G1".into(),
        detail: None,
    };
    assert!(encode_action(ENTRIES, ActionScheme::Character, &action).is_empty());
}
