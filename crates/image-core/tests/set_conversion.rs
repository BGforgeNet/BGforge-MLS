use image_core::{
    Animation, ColourModel, Frame,
    animation_set::{Action, ActionId, ActionRef, ActionScheme, Cycles, Direction, Facing},
    set_conversion::{Target, rebuild},
};
use image_core::{
    animation_set::{ActionEntry, Identity, Set, Variant},
    set_conversion::{Naming, convert},
};
use std::{collections::BTreeMap, rc::Rc};

fn set(actions: Vec<Action>) -> Set<Animation> {
    Set {
        identity: Identity {
            source_id: 1,
            code: "BODY".into(),
            name: "body".into(),
            source_flavour: "bgee".into(),
            source_section: None,
        },
        variants: vec![Variant {
            armour: Some(1),
            files: vec![("BODY".into(), Rc::new(source()))],
            actions,
        }],
    }
}

#[test]
fn whole_set_conversion_reserves_distinct_art_before_filling_alias_names() {
    let entries = [
        ActionEntry {
            code: "AA",
            id: ActionId::Stand,
            detail: None,
        },
        ActionEntry {
            code: "AB",
            id: ActionId::Stand,
            detail: None,
        },
    ];
    let naming = Naming {
        scheme: ActionScheme::FalloutCritter,
        entries: &entries,
        prefix: "NEW",
        armour: true,
        one_file_per_action: true,
        layouts: BTreeMap::new(),
    };
    let mut one = action(Cycles::Ordered {
        sequence_indices: vec![0],
    });
    one.action.id = ActionId::Stand;
    let mut two = one.clone();
    two.band = 1;
    two.cycles = Cycles::Ordered {
        sequence_indices: vec![1],
    };
    let source = set(vec![one, two]);
    let result = convert(&source, &target(), &naming, 0).unwrap();
    assert_eq!(
        result.files.iter().map(|file| file.resref.as_str()).collect::<Vec<_>>(),
        ["NEW1AA", "NEW1AB"]
    );
    assert_eq!(result.files[0].animation.sequences, [vec![0]]);
    assert_eq!(result.files[1].animation.sequences, [vec![0, 0]]);
}

#[test]
fn a_missing_action_name_refuses_the_bundle_without_partial_files() {
    let naming = Naming {
        scheme: ActionScheme::FalloutCritter,
        entries: &[],
        prefix: "NEW",
        armour: false,
        one_file_per_action: true,
        layouts: BTreeMap::new(),
    };
    let source = set(vec![action(Cycles::Ordered {
        sequence_indices: vec![0],
    })]);
    assert!(convert(&source, &target(), &naming, 0).is_err());
}

#[test]
fn multiple_armour_levels_refuse_a_naming_family_without_levels() {
    let naming = Naming {
        scheme: ActionScheme::CycleNumbers,
        entries: &[],
        prefix: "NEW",
        armour: false,
        one_file_per_action: false,
        layouts: BTreeMap::new(),
    };
    let mut source = set(vec![action(Cycles::Ordered {
        sequence_indices: vec![0],
    })]);
    source.variants.push(source.variants[0].clone());
    assert!(convert(&source, &target(), &naming, 0).is_err());
}

fn source() -> Animation {
    Animation {
        model: ColourModel::Rgba,
        frames: vec![Frame {
            width: 2,
            height: 1,
            offset_x: 1,
            offset_y: -3,
            pixels: vec![1, 2, 3, 255, 4, 5, 6, 128],
        }],
        sequences: vec![vec![0], vec![0, 0]],
        ..Animation::default()
    }
}
fn action(cycles: Cycles) -> Action {
    Action {
        label: "walk".into(),
        action: ActionRef {
            scheme: ActionScheme::ActionCodes,
            id: ActionId::Walk,
            code: "WK".into(),
            detail: None,
        },
        resrefs: vec!["BODY".into()],
        band: 0,
        reversed: None,
        cycles,
    }
}
fn target() -> Target {
    Target {
        label: "paired directions".into(),
        stored: vec![Facing::W, Facing::E],
        shown: vec![Facing::W, Facing::E],
        slots: vec![Facing::W, Facing::E],
        rotations: false,
        fixed_palette: false,
        weapons_in_art: false,
    }
}

#[test]
fn mirrored_rgba_frames_share_one_new_pool_entry_and_preserve_source() {
    let source = source();
    let original = source.clone();
    let actions = [action(Cycles::Directional {
        directions: vec![Direction {
            facing: Facing::W,
            sequence_index: 1,
        }],
    })];
    let built = rebuild(&source, &actions, &target()).unwrap();
    assert_eq!(source, original);
    assert_eq!(built.frames.len(), 2);
    assert_eq!(built.sequences, [vec![0, 0], vec![1, 1]]);
    assert_eq!(built.frames[1].pixels, [4, 5, 6, 128, 1, 2, 3, 255]);
    assert_eq!(built.frames[1].offset_x, 0);
    assert_eq!(built.frames[1].offset_y, -3);
}

#[test]
fn reversed_playback_is_baked_into_each_target_cycle() {
    let mut source = source();
    source.frames.push(Frame {
        pixels: vec![7, 8, 9, 255, 10, 11, 12, 255],
        ..source.frames[0].clone()
    });
    source.sequences[1] = vec![0, 1];
    let mut action = action(Cycles::Directional {
        directions: vec![Direction {
            facing: Facing::W,
            sequence_index: 1,
        }],
    });
    action.reversed = Some(true);
    let built = rebuild(&source, &[action], &target()).unwrap();
    assert_eq!(built.sequences, [vec![1, 0], vec![3, 2]]);
}

#[test]
fn undeclared_cycles_keep_order_and_one_still_can_fill_rotations() {
    let source = source();
    let mut target = target();
    target.rotations = true;
    let built = rebuild(
        &source,
        &[action(Cycles::Ordered {
            sequence_indices: vec![0],
        })],
        &target,
    )
    .unwrap();
    assert_eq!(built.sequences, [vec![0], vec![0]]);
    target.rotations = false;
    let built = rebuild(
        &source,
        &[action(Cycles::Ordered {
            sequence_indices: vec![1, 0],
        })],
        &target,
    )
    .unwrap();
    assert_eq!(built.sequences, [vec![0, 0], vec![0]]);
}

#[test]
fn a_coarse_direction_set_cannot_fill_a_fine_target() {
    let mut target = target();
    target.stored.push(Facing::Nw);
    target.slots.push(Facing::Nw);
    let action = action(Cycles::Directional {
        directions: vec![Direction {
            facing: Facing::W,
            sequence_index: 0,
        }],
    });
    assert!(rebuild(&source(), &[action], &target).is_err());
}

#[test]
fn unfilled_mirrored_slots_remain_empty_in_each_band() {
    let mut target = target();
    target.stored = vec![Facing::W];
    let actions = vec![
        action(Cycles::Directional {
            directions: vec![Direction {
                facing: Facing::W,
                sequence_index: 1
            }]
        });
        2
    ];
    let built = rebuild(&source(), &actions, &target).unwrap();
    assert_eq!(built.sequences, [vec![0, 0], vec![], vec![0, 0], vec![]]);
}
