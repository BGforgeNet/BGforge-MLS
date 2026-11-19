//! The Infinity Engine's script-bearing formats: DLG read and build, and BCS read, write, decompile and compile,
//! each held to its TypeScript implementation (`binary/src/dlg`, `compilers/bcs/src`) by a corpus parity check.
//!
//! The default `baf` feature enables source compilation and builds the generated BAF grammar. Disable default
//! features to use the DLG codec, BCS model and codec, IDS tables, signatures and decompiler without the grammar,
//! a C compiler or Node.

pub mod bcs;
pub mod dlg;
