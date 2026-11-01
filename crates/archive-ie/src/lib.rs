#![warn(
    missing_docs,
    unreachable_pub,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc
)]
//! An Infinity Engine install's resource namespace: `chitin.key`, its BIF archives (plain and zlib-compressed) and
//! the `override` folder on top, resolved the way WeiDU resolves it. All file access goes through [`FileSystem`],
//! which the host implements.

pub mod bif;
mod error;
mod fs;
pub mod game;
pub mod key;
pub mod resource_type;
pub mod tlk;

pub use error::Error;
pub use fs::FileSystem;
pub use game::{Game, Location, Origin, ResourceRef};
