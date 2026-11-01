//! The mod-script engine: a TypeScript subset (`SUBSET.md`) parsed with oxc, type-checked and lowered to an IR
//! (`front`), and run by an interpreter (`interp`) whose host provides the game operations.

pub mod front;
pub mod interp;
pub mod inventory;
pub mod ir;
pub mod ty;
pub mod value;
