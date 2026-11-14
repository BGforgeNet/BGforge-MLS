#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(mut bam) = image_ie::bam::Bam::open(bytes.to_vec()) {
        for i in 0..bam.frames.len().min(4) {
            let _ = bam.decode_diagnosed(i);
            let _ = bam.raw_encoding(i);
        }
        assert_eq!(bam.unchanged_bytes(), bytes);
    }
    if let Ok(bmp) = image_ie::bmp::Bmp::open(bytes.to_vec()) {
        let _ = bmp.decode();
        assert_eq!(bmp.unchanged_bytes(), bytes);
    }
});
