use formats_ie::tlk::{SPEC, Tlk};

fn fixture() -> Vec<u8> {
    let mut bytes = b"TLK V1  \x03\0\x02\0\0\0\x46\0\0\0".to_vec();
    let mut first = [0_u8; 26];
    first[0] = 1;
    first[2..10].copy_from_slice(b"SOUND\0\x80\xff");
    first[10..14].copy_from_slice(&0xfedc_ba98_u32.to_le_bytes());
    first[14..18].copy_from_slice(&7_u32.to_le_bytes());
    first[22..26].copy_from_slice(&8_u32.to_le_bytes());
    bytes.extend(first);
    let mut second = [0_u8; 26];
    second[18..22].copy_from_slice(&8_u32.to_le_bytes());
    bytes.extend(second);
    bytes.extend(b"Hi\0thereTRAILER");
    bytes
}

#[test]
fn raw_fields_and_unchanged_bytes_survive_display() {
    let bytes = fixture();
    let table = Tlk::parse(bytes.clone()).unwrap();
    assert_eq!(table.language_id(), 3);
    assert_eq!(table.count(), 2);
    let entry = table.entry(0).unwrap();
    assert_eq!(entry.sound, *b"SOUND\0\x80\xff");
    assert_eq!(entry.volume, 0xfedc_ba98);
    assert_eq!(entry.pitch, 7);
    assert_eq!(table.read(0).unwrap(), Some(b"Hi\0there".as_slice()));
    assert_eq!(table.read(1).unwrap(), Some(b"".as_slice()));
    assert_eq!(table.read(2).unwrap(), None);
    assert_eq!(table.encode().unwrap(), bytes);
    assert!(table.validate().is_empty());
    assert!(SPEC.contains("first-exact-raw-text-with-zero-sound"));
}

#[test]
fn corrupt_ranges_open_but_unsafe_writes_refuse() {
    let mut bytes = fixture();
    bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    let table = Tlk::parse(bytes).unwrap();
    assert!(!table.validate().is_empty());
    assert!(table.read(0).is_err());
    assert_eq!(table.read(1).unwrap(), Some(b"".as_slice()));
    assert!(table.encode().is_err());
    for size in 18..70 {
        assert!(Tlk::parse(fixture()[..size].to_vec()).is_ok());
    }
    assert!(Tlk::parse(fixture()[..17].to_vec()).is_err());
    let mut bytes = fixture();
    bytes[6..8].copy_from_slice(b"xy");
    assert!(Tlk::parse(bytes).is_ok());
}

#[test]
fn append_reuses_only_silent_exact_bytes_and_keeps_metadata() {
    let mut table = Tlk::parse(fixture()).unwrap();
    assert_eq!(table.append(b"Hi\0there").unwrap(), 2);
    assert_eq!(table.append(b"Hi\0there").unwrap(), 2);
    assert_eq!(table.entry(2).unwrap().flags, 7);
    assert_eq!(table.entry(0).unwrap().volume, 0xfedc_ba98);
    assert_eq!(table.text(2), Some(b"Hi\0there".as_slice()));
    assert!(Tlk::parse(table.encode().unwrap()).unwrap().validate().is_empty());
}

#[test]
fn raw_text_is_not_transcoded_or_nul_trimmed() {
    let mut bytes = fixture();
    bytes[70] = 0xc0;
    let table = Tlk::parse(bytes).unwrap();
    assert_eq!(table.read(0).unwrap(), Some(b"\xc0i\0there".as_slice()));
}

#[test]
fn a_header_backed_read_distinguishes_unloaded_entries_from_truncation() {
    let bytes = fixture();
    let header = Tlk::parse_index(bytes[..18].to_vec(), bytes.len()).unwrap();
    assert_eq!(header.validate()[0].code, "not-loaded");
    assert_eq!(header.external_range(0, &bytes[18..44]).unwrap(), Some(70..78));
    assert_eq!(header.external_range(1, &bytes[44..70]).unwrap(), Some(0..0));
    assert!(header.external_range(0, &bytes[18..43]).is_err());
    assert!(header.encode().is_err());
    assert_eq!(
        Tlk::parse(bytes[..18].to_vec()).unwrap().validate()[0].code,
        "unreadable"
    );
}
