use image_core::animation_set::Cycles;
use image_ie::{
    animation_index::build_index,
    animation_set::{read, write},
    bam::Bam,
    bamc,
};
use std::{collections::BTreeMap, rc::Rc};

fn source() -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    include_str!("fixtures/raw-rle.bam.hex")
        .split_whitespace()
        .flat_map(|part| part.as_bytes().as_chunks::<2>().0)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

#[test]
fn source_owned_set_keeps_ordered_cycles_and_exact_bamc_artifacts() {
    let set = build_index(
        b"0x1000 TEST\n",
        b"",
        &[("1000", Some(b"[effect]\nresref=TEST\n".as_slice()))],
        None,
    )
    .remove(0);
    let bytes = bamc::encode(&source().unwrap()).unwrap();
    let resources = BTreeMap::from([("TEST".into(), bytes.clone())]);
    let result = read(&set, "bgee", &resources).unwrap();
    assert_eq!(result.set.identity.source_id, 0x1000);
    assert_eq!(result.set.identity.source_flavour, "bgee");
    assert_eq!(result.set.variants.len(), 1);
    assert_eq!(
        result.set.variants[0].actions[0].cycles,
        Cycles::Ordered {
            sequence_indices: vec![0]
        }
    );
    let writes = write(&result.set, &BTreeMap::new()).unwrap();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].resref, "TEST");
    assert_eq!(writes[0].bytes, bytes);
    let mut edited = result.set.variants[0].files[0].1.animation().unwrap();
    edited.frames[0].offset_x = -10;
    let writes = write(&result.set, &BTreeMap::from([("TEST".into(), edited.clone())])).unwrap();
    let reopened = Bam::open(writes[0].bytes.clone()).unwrap();
    assert!(reopened.compressed());
    assert_eq!(reopened.animation().unwrap(), edited);
}

#[test]
fn read_retains_unreadable_members_and_shares_files_between_variants() {
    let mut set = build_index(
        b"0x7000 TEST\n",
        b"",
        &[("7000", Some(b"[monster_old]\nresref=TEST\n".as_slice()))],
        None,
    )
    .remove(0);
    set.prefix_by_armour.push((2, "TEST".into()));
    let resources = BTreeMap::from([
        ("TESTG1".into(), source().unwrap()),
        ("TESTG2".into(), b"broken".to_vec()),
    ]);
    let result = read(&set, "bgee", &resources).unwrap();
    assert!(
        result
            .inventory
            .iter()
            .any(|member| member.resref == "TESTG2" && member.error.is_some())
    );
    assert!(!result.set.variants.is_empty());
    let documents: Vec<_> = result
        .set
        .variants
        .iter()
        .flat_map(|v| &v.files)
        .filter(|(name, _)| name == "TESTG1")
        .map(|(_, d)| d)
        .collect();
    assert_eq!(documents.len(), 2);
    assert!(Rc::ptr_eq(documents[0], documents[1]));
    assert_eq!(write(&result.set, &BTreeMap::new()).unwrap().len(), 1);
}
