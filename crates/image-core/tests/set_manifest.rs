use image_core::set_manifest::read;
use serde_json::json;

#[test]
fn frozen_manifest_discards_unmapped_fields_and_keeps_named_directories() {
    let input = json!({
        "manifestVersion": 1, "kind": "bgforge-animation-set", "extra": true,
        "source": { "id": 4660, "title": "Ogre", "flavour": "bg2ee", "extra": "ignored" },
        "members": [{ "resref": "MOGRG1", "armour": 2, "directory": "01-attack", "extra": 42 }]
    });
    let manifest = read(&input).unwrap();
    assert_eq!(
        serde_json::to_value(manifest).unwrap(),
        json!({
            "manifestVersion": 1, "kind": "bgforge-animation-set",
            "source": { "id": 4660.0, "title": "Ogre", "flavour": "bg2ee" },
            "members": [{ "resref": "MOGRG1", "armour": 2.0, "directory": "01-attack" }]
        })
    );
}

#[test]
fn validates_kind_version_source_and_members() {
    for value in [
        json!(null),
        json!({}),
        json!({"manifestVersion": 2, "kind": "bgforge-animation-set"}),
        json!({"manifestVersion": 1, "kind": "bgforge-animation-set", "source": {"id": 1, "title": "A"}, "members": [{"resref": "A"}]}),
    ] {
        assert!(read(&value).is_err(), "{value}");
    }
    let manifest = read(&json!({"manifestVersion": 1, "kind": "bgforge-animation-set", "source": {"id": 1, "title": "A"}, "members": []})).unwrap();
    assert!(manifest.source.flavour.is_none());
}
