use image_core::animation_set::Facing;
use image_ie::{
    animation_bands::{file_bands, stances},
    animation_directions::{PartTables, Sequence},
    animation_index::build_index,
};
use std::collections::BTreeMap;

fn tables(cycles: usize) -> PartTables {
    PartTables {
        sequences: (0..cycles)
            .map(|_| Sequence {
                frame_refs: vec![0, 1],
                facing: Facing::None,
            })
            .collect(),
        frame_count: 2,
        frame_areas: vec![4, 4],
    }
}

#[test]
fn untagged_two_cycle_art_stays_ordered() {
    let result = file_bands(&[tables(2)], None, false, None).unwrap();
    assert_eq!(result.confidence, "inferred");
    assert_eq!(result.bands[0].len(), 2);
    assert_eq!(result.bands[0][0].facing, Facing::None);
}

#[test]
fn declared_wide_bands_keep_declared_confidence() {
    let result = file_bands(&[tables(32)], Some(16), false, None).unwrap();
    assert_eq!(result.confidence, "declared");
    assert_eq!(result.bands.len(), 2);
    assert_eq!(result.scheme, None);
}

#[test]
fn shared_death_band_exposes_a_reversed_get_up() {
    let ini = [("7000", Some(b"[monster_old]\nresref=TEST\n".as_slice()))];
    let set = build_index(b"0x7000 TEST\n", b"", &ini, None).remove(0);
    let parts = BTreeMap::from([("TESTG1".into(), tables(48))]);
    let result = stances(&set, 1, &|name| parts.contains_key(name), &parts).unwrap();
    assert!(
        result
            .iter()
            .any(|row| row.code.as_deref() == Some("GU") && row.reversed == Some(true))
    );
}
