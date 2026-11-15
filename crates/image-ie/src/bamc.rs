//! Bounded BAMC wrapper compression. Documents own the inflated payload.
use image_core::{Error, MAX_INFLATED_BYTES};

pub const SPEC: &str = include_str!("../spec/bamc.json");
pub fn declared_size(bytes: &[u8]) -> Result<usize, Error> {
    if !bytes.starts_with(b"BAMCV1  ") {
        return Err(Error::NotFormat);
    }
    if bytes.len() < 12 {
        return Err(Error::Unreadable("BAMC header is truncated".into()));
    }
    let declared = crate::bytes::offset(bytes, 8)?;
    if declared > MAX_INFLATED_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(declared)
}
pub fn decode(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    declared_size(bytes)?;
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes[12..], MAX_INFLATED_BYTES)
        .map_err(|e| Error::Unreadable(format!("BAMC inflate failed: {e:?}")))
}
pub fn encode(inner: &[u8]) -> Result<Vec<u8>, Error> {
    if inner.len() > MAX_INFLATED_BYTES {
        return Err(Error::TooLarge);
    }
    if !inner.starts_with(b"BAM V1  ") {
        return Err(Error::Invalid(
            "BAMC output requires an uncompressed BAM v1 payload".into(),
        ));
    }
    let document = crate::bam::Bam::open(inner.to_vec())?;
    if document.diagnostics.iter().any(|issue| issue.code != "frame-reference") {
        return Err(Error::Invalid("BAMC output requires readable BAM v1 tables".into()));
    }
    document.animation()?.validate()?;
    let data = miniz_oxide::deflate::compress_to_vec_zlib(inner, 6);
    let mut out = b"BAMCV1  ".to_vec();
    out.extend(u32::try_from(inner.len()).map_err(|_| Error::TooLarge)?.to_le_bytes());
    out.extend(data);
    Ok(out)
}
