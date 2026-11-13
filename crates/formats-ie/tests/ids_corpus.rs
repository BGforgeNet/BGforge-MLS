//! Native symbols over the same physical corpus as the packaged boundary gate.
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn native_aliases_match_the_independent_corpus_digests() -> Result<(), Box<dyn std::error::Error>> {
    let Some(inputs) = std::env::var_os("BGFORGE_IDS_CORPUS") else {
        eprintln!("SKIP native IDS corpus: set BGFORGE_IDS_CORPUS to captured corpus frames");
        return Ok(());
    };
    let goldens: serde_json::Value =
        serde_json::from_str(include_str!("../../../server/test/fixtures/core/ids-parity.json"))?;
    let mut count = 0;
    for input in std::env::split_paths(&inputs) {
        let data = std::fs::read(input)?;
        let mut cursor = Cursor::new(data.as_slice());
        while cursor.position() < data.len() as u64 {
            let mut header = [0; 8];
            cursor.read_exact(&mut header)?;
            let name_len = u32::from_le_bytes(header[..4].try_into()?) as usize;
            let byte_len = u32::from_le_bytes(header[4..].try_into()?) as usize;
            if name_len + byte_len > data.len().saturating_sub(cursor.position() as usize) {
                return Err("truncated IDS corpus frame".into());
            }
            let mut name = vec![0; name_len];
            cursor.read_exact(&mut name)?;
            let mut bytes = vec![0; byte_len];
            cursor.read_exact(&mut bytes)?;
            let key = digest(&bytes);
            let expected = goldens["cases"][&key]["aliases"]
                .as_str()
                .ok_or("missing independent IDS digest")?;
            // The inventoried values are within both numeric domains; edge-domain cases have separate tests.
            let table = formats_ie::ids::native_table(&bytes);
            let actual = digest(&serde_json::to_vec(&table.groups)?);
            assert_eq!(actual, expected, "{}", String::from_utf8_lossy(&name));
            count += 1;
        }
    }
    assert!(count > 0, "the native IDS corpus must not be empty");
    eprintln!("Native IDS corpus: {count} copies; zero differences");
    Ok(())
}
