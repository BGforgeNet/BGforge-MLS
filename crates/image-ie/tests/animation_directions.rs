use image_core::animation_set::Facing;
use image_ie::animation_directions::{PartTables, Sequence, bands_of_stride, interpret, merge_parts};

fn sequence(refs: &[i64]) -> Sequence {
    Sequence {
        frame_refs: refs.into(),
        facing: Facing::None,
    }
}

#[test]
fn base_fingerprint_discards_dummy_east_and_invalid_sentinels() {
    let mut sequences = vec![sequence(&[0, 1]); 5];
    sequences.extend([sequence(&[2, 2]), sequence(&[65535]), sequence(&[2])]);
    let analysis = interpret(&sequences, 3).unwrap();
    assert!(analysis.detected);
    assert_eq!(analysis.scheme, "ie8");
    assert_eq!(analysis.groups[0].len(), 5);
    assert_eq!(analysis.groups[0][4].facing, Facing::N);
}

#[test]
fn short_partial_arc_is_inferred_and_tiny_ordered_files_are_not_directions() {
    let sequences = vec![sequence(&[0, 1]); 6];
    let analysis = interpret(&sequences, 2).unwrap();
    assert!(!analysis.detected);
    assert_eq!(analysis.groups[0].len(), 6);
    assert!(interpret(&sequences[..2], 2).is_none());
}

#[test]
fn declared_coarse_wheel_retains_slot_indices_and_folds_facings() {
    let sequences = vec![sequence(&[0, 1]); 16];
    let bands = bands_of_stride(&sequences, 2, 16, true).unwrap();
    assert_eq!(bands[0].len(), 16);
    assert_eq!(bands[0][1].facing, Facing::S);
    assert_eq!(bands[0][2].facing, Facing::Sw);
    assert_eq!(bands[0][15].seq_index, 15);
}

#[test]
fn ambiguous_block_count_uses_uniformity_and_prefers_the_fine_arc_on_a_tie() {
    let sequences: Vec<_> = (0..72).map(|_| sequence(&[0, 1])).collect();
    let analysis = interpret(&sequences, 2).unwrap();
    assert_eq!(analysis.scheme, "ie9");
    assert!(analysis.detected);
    assert_eq!(analysis.groups.len(), 8);
}

#[test]
fn merged_tables_prefer_animation_then_still_art_and_count_contributors() {
    let parts = [
        PartTables {
            sequences: vec![sequence(&[0, 1]), sequence(&[2])],
            frame_count: 3,
            frame_areas: vec![4, 4, 1],
        },
        PartTables {
            sequences: vec![sequence(&[0]), sequence(&[1])],
            frame_count: 2,
            frame_areas: vec![1, 8],
        },
    ];
    let merged = merge_parts(&parts).unwrap();
    assert_eq!(merged.sequences[0].frame_refs, [0, 1]);
    assert_eq!(merged.sequences[1].frame_refs, [1]);
    assert_eq!(merged.contributors, 2);
    assert_eq!(merged.holds_art, [true, true]);
}
