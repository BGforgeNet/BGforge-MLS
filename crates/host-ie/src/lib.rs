//! The installer host independent of the script engine: the host operations a mod reaches, the modules an embedded
//! engine loads (TypeScript with its types stripped, the native modules, the bootstrap), and the run around them.
//! Each engine binding converts its values to and from [`value::Val`] and runs a callback for the operations that
//! call back into the script.

pub mod game;
pub mod harness;
pub mod modules;
pub mod ops;
pub mod value;
pub mod weidu;
