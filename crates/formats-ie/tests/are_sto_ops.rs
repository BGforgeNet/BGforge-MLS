//! Area and store item removal over hand-built files. Against WeiDU's own `DELETE_AREA_ITEM` and
//! `DELETE_STORE_ITEM` on real installs the removal is checked by `tmp/poc/delete-oracle.sh`; these pin the rules.

use formats_ie::diagnostic::Code;
use formats_ie::{are, sto};

const ARE_HEADER: usize = 0x11c;
const CONTAINER: usize = 0xc0;
const ARE_ITEM: usize = 0x14;

fn put32(bytes: &mut [u8], at: usize, value: usize) {
    let value = u32::try_from(value).unwrap_or(u32::MAX);
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put16(bytes: &mut [u8], at: usize, value: usize) {
    let value = u16::try_from(value).unwrap_or(u16::MAX);
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

/// An area with two containers holding items [0, 2) and [2, 3), the item table, then a vertex section after it.
fn area() -> Vec<u8> {
    let containers_at = ARE_HEADER;
    let items_at = containers_at + 2 * CONTAINER;
    let vertices_at = items_at + 3 * ARE_ITEM;
    let mut bytes = vec![0; vertices_at + 8];
    bytes[..8].copy_from_slice(b"AREAV1.0");
    put32(&mut bytes, 0x70, containers_at);
    put16(&mut bytes, 0x74, 2);
    put16(&mut bytes, 0x76, 3);
    put32(&mut bytes, 0x78, items_at);
    put32(&mut bytes, 0x7c, vertices_at);
    put16(&mut bytes, 0x80, 2);
    for (c, (first, count)) in [(0, 2), (2, 1)].into_iter().enumerate() {
        put32(&mut bytes, containers_at + c * CONTAINER + 0x40, first);
        put32(&mut bytes, containers_at + c * CONTAINER + 0x44, count);
    }
    for (i, name) in [b"POTN08", b"SW1H01", b"POTN08"].into_iter().enumerate() {
        bytes[items_at + i * ARE_ITEM..items_at + i * ARE_ITEM + 6].copy_from_slice(name);
    }
    bytes
}

fn are_doc(bytes: &[u8]) -> are::Doc {
    match are::decode(bytes) {
        Ok((doc, diagnostics)) => {
            assert_eq!(diagnostics, vec![]);
            doc
        }
        Err(refused) => panic!("refused: {refused}"),
    }
}

#[test]
fn an_area_encodes_to_itself() {
    let source = area();
    assert_eq!(are_doc(&source).encode(), source);
}

#[test]
fn removing_an_area_item_relinks_the_containers_and_moves_the_later_sections() {
    let source = area();
    let mut doc = are_doc(&source);
    doc.remove_item(0).unwrap();
    assert_eq!(doc.item_count(), Some(2));
    assert_eq!(doc.container_items(0).unwrap(), (0, 1));
    assert_eq!(doc.container_items(1).unwrap(), (1, 1));
    let bytes = doc.encode();
    assert_eq!(bytes.len(), source.len() - ARE_ITEM);
    let vertices_at = u32::from_le_bytes([bytes[0x7c], bytes[0x7d], bytes[0x7e], bytes[0x7f]]) as usize;
    assert_eq!(vertices_at, ARE_HEADER + 2 * CONTAINER + 2 * ARE_ITEM);
    assert_eq!(
        doc.get(are::Place::Item(0), "item").unwrap(),
        are::Value::Chars(b"SW1H01".to_vec())
    );
}

#[test]
fn removing_the_item_between_two_ranges_moves_only_the_later_container() {
    let mut doc = are_doc(&area());
    doc.remove_item(2).unwrap();
    assert_eq!(doc.container_items(0).unwrap(), (0, 2));
    assert_eq!(doc.container_items(1).unwrap(), (2, 0));
}

#[test]
fn a_container_range_past_the_item_table_is_a_structural_error() {
    let mut source = area();
    put32(&mut source, ARE_HEADER + CONTAINER + 0x44, 5);
    let (_, diagnostics) = are::decode(&source).unwrap();
    assert_eq!(
        diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::ItemRangeOutsideTable]
    );
}

#[test]
fn a_container_range_is_structure_the_removal_maintains() {
    let mut doc = are_doc(&area());
    let refused = doc
        .set(are::Place::Container(0), "itemCount", &are::Value::Int(9))
        .unwrap_err();
    assert_eq!(refused.code, Code::ReadOnly);
    doc.set(are::Place::Item(1), "item", &are::Value::Chars(b"sw1h02".to_vec()))
        .unwrap();
}

/// A store with three items for sale followed by one cure.
fn store() -> Vec<u8> {
    let items_at = 0x9c;
    let cures_at = items_at + 3 * 0x1c;
    let mut bytes = vec![0; cures_at + 0x0c];
    bytes[..8].copy_from_slice(b"STORV1.0");
    put32(&mut bytes, 0x2c, items_at);
    put32(&mut bytes, 0x34, items_at);
    put32(&mut bytes, 0x38, 3);
    put32(&mut bytes, 0x4c, items_at);
    put32(&mut bytes, 0x70, cures_at);
    put32(&mut bytes, 0x74, 1);
    for (i, name) in [b"POTN08", b"SW1H01", b"POTN08"].into_iter().enumerate() {
        bytes[items_at + i * 0x1c..items_at + i * 0x1c + 6].copy_from_slice(name);
    }
    bytes
}

#[test]
fn removing_a_store_item_moves_the_sections_after_the_items() {
    let source = store();
    let (mut doc, diagnostics) = sto::decode(&source).unwrap();
    assert_eq!(diagnostics, vec![]);
    doc.remove_item(1).unwrap();
    let bytes = doc.encode();
    let read = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    assert_eq!(
        [read(0x38), read(0x70), read(0x34), read(0x2c), read(0x4c)],
        [2, 0x9c + 2 * 0x1c, 0x9c, 0x9c, 0x9c]
    );
    assert_eq!(
        doc.get(sto::Place::Item(1), "name").unwrap(),
        sto::Value::Chars(b"POTN08".to_vec())
    );
}

#[test]
fn a_file_of_another_format_is_refused() {
    assert!(matches!(sto::decode(&area()), Err(sto::Refused::Signature { .. })));
    // The store is shorter than an area header, which decode checks before the signature.
    assert!(matches!(
        are::decode(&store()),
        Err(are::Refused::TooShort { len: 252, need: 0x11c })
    ));
    let mut padded = store();
    padded.resize(0x11c, 0);
    assert!(matches!(are::decode(&padded), Err(are::Refused::Signature { .. })));
}
