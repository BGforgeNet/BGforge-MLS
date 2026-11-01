#![warn(
    missing_docs,
    unreachable_pub,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc
)]
//! Infinity Engine file formats: decode, encode and validate, with field tables generated from the format specs.

pub mod are;
pub mod cre;
pub mod diagnostic;
mod inplace;
pub mod itm;
mod json;
pub mod record;
pub mod sto;
pub mod store;
pub mod table;
