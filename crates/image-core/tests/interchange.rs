use image_core::{
    Animation, Frame,
    interchange::{Manifest, Meta, export_directory, import_directory},
};
#[test]
fn frozen_directory_paths_metadata_and_indexed_pixels() {
    let anim = Animation {
        frames: vec![Frame {
            width: 2,
            height: 1,
            offset_x: -3,
            offset_y: 2,
            pixels: vec![1, 2],
        }],
        sequences: vec![vec![0]],
        ..Animation::default()
    };
    let meta = Meta {
        source_format: "frm".into(),
        fps: Some(10),
        ..Meta::default()
    };
    let files = export_directory(&anim, &meta, &["NE".into()]).unwrap();
    assert!(files.contains_key("NE/000.png"));
    let manifest: Manifest = serde_json::from_slice(&files["manifest.json"]).unwrap();
    assert_eq!(manifest.manifest_version, 1);
    assert_eq!(manifest.kind, "bgforge-animation");
    assert_eq!(manifest.sequences[0].offsets, vec![[-3, 2]]);
    let (decoded, restored) = import_directory(&files).unwrap();
    assert_eq!(restored, manifest);
    assert_eq!(decoded.frames, anim.frames);
    assert_eq!(decoded.palette, anim.palette);
}
