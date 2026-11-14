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
pub mod eff;
pub mod ids;
pub mod ie_common;
pub mod ini;
mod inplace;
pub mod itm;
mod json;
pub mod record;
pub mod spl;
pub mod sto;
pub mod store;
pub mod table;
pub mod text_resource;
pub mod tlk;
pub mod tra;
pub mod two_da;
