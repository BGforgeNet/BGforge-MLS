//! Infinity Engine image documents and creature palettes.
pub mod animation_actions;
pub mod animation_bands;
pub mod animation_directions;
pub mod animation_document;
pub mod animation_groups;
pub mod animation_index;
pub mod animation_ini;
pub mod animation_members;
pub mod animation_set;
pub mod bam;
pub mod bam_v2;
pub mod bamc;
pub mod bc;
pub mod bmp;
pub mod colours;
pub mod pair;
pub mod pvrz;

mod bytes {
    use image_core::Error;
    pub fn u16_at(b: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([b[at], b[at + 1]])
    }
    pub fn i16_at(b: &[u8], at: usize) -> i16 {
        i16::from_le_bytes([b[at], b[at + 1]])
    }
    pub fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }
    pub fn offset(b: &[u8], at: usize) -> Result<usize, Error> {
        usize::try_from(u32_at(b, at)).map_err(|_| Error::TooLarge)
    }
    pub fn range(b: &[u8], start: usize, len: usize) -> bool {
        start.checked_add(len).is_some_and(|end| end <= b.len())
    }
}
