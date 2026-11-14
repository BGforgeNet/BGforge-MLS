use image_core::{Animation, ColourModel, Frame, set_composition::compose};

fn part(x: i32, pixels: &[u8], sequences: Vec<Vec<usize>>) -> Animation {
    Animation {
        model: ColourModel::Indexed,
        palette: Some([[0, 0, 0, 255]; 256]),
        frames: vec![
            Frame {
                width: 2,
                height: 1,
                offset_x: x,
                offset_y: 3,
                pixels: pixels.into(),
            },
            Frame {
                width: 2,
                height: 1,
                offset_x: x,
                offset_y: 3,
                pixels: pixels.iter().map(|p| p + 1).collect(),
            },
        ],
        sequences,
        ..Animation::default()
    }
}

#[test]
fn quadrants_compose_at_shared_anchors_and_share_repeated_combinations() {
    let left = part(2, &[1, 2], vec![vec![0, 1, 0], vec![1, 0]]);
    let right = part(0, &[3, 4], vec![vec![0, 1, 0], vec![1, 0]]);
    let composed = compose(&[&left, &right], 0).unwrap().unwrap();
    assert_eq!(composed.frames.len(), 2);
    assert_eq!(composed.frames[0].pixels, [1, 2, 3, 4]);
    assert_eq!(
        (
            composed.frames[0].width,
            composed.frames[0].height,
            composed.frames[0].offset_x,
            composed.frames[0].offset_y
        ),
        (4, 1, 2, 3)
    );
    assert_eq!(composed.sequences, [vec![0, 1, 0], vec![1, 0]]);
}

#[test]
fn inconsistent_spatial_cycles_refuse_instead_of_pairing_different_moments() {
    let one = part(2, &[1, 2], vec![vec![0, 1]]);
    let two = part(0, &[3, 4], vec![vec![0, 1, 0]]);
    assert_eq!(compose(&[&one, &two], 0).unwrap(), None);
}

#[test]
fn paired_files_keep_the_longer_real_cycle_and_extended_eastern_table() {
    let base = part(2, &[1, 2], vec![vec![0, 1, 0], vec![0]]);
    let east = part(0, &[3, 4], vec![vec![0], vec![0, 1, 0], vec![0, 1]]);
    let composed = compose(&[&base, &east], 0).unwrap().unwrap();
    assert_eq!(composed.sequences.len(), 3);
    assert_eq!(composed.frames[composed.sequences[0][0]].pixels, [1, 2]);
    assert_eq!(composed.frames[composed.sequences[1][0]].pixels, [3, 4]);
}

#[test]
fn transparent_margins_do_not_erase_overlapping_art() {
    let one = part(0, &[1, 0], vec![vec![0]]);
    let two = part(0, &[0, 2], vec![vec![0]]);
    assert_eq!(compose(&[&one, &two], 0).unwrap().unwrap().frames[0].pixels, [1, 2]);
}
