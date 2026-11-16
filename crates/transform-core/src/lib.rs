//! Game-neutral TypeScript parsing and a resumable module snapshot boundary.
//!
//! This layer validates syntax and retains authored source. It performs no evaluation, tree shaking or output
//! lowering. Hosts resolve identities (including package exports) and return immutable snapshots; they never
//! supply executable callbacks to the parser. Byte ranges are half-open UTF-8; editor lines and UTF-16 columns
//! are zero-based. CRLF is one line break. Refusal and warning locations use the same coordinates.

mod parse;
mod service;
pub use parse::parse;
use serde::{Deserialize, Serialize};
pub use service::Service;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub id: String,
    pub revision: String,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "camelCase", deny_unknown_fields)]
pub enum TranslationPolicy {
    Source,
    Override { tag: Option<String> },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub importer: String,
    pub specifier: String,
    /// `None` records a completed host lookup that found no module.
    pub target: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The unsaved entry always takes precedence over the snapshot inventory.
    pub entry: Snapshot,
    pub modules: Vec<Snapshot>,
    pub resolutions: Vec<Resolution>,
    pub translation: TranslationPolicy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub byte: u32,
    pub line: u32,
    pub column: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start: Position,
    pub end: Position,
}
impl SourceSpan {
    pub fn at(text: &str, start: u32, end: u32) -> Self {
        fn position(text: &str, offset: u32) -> Position {
            let end = (offset as usize).min(text.len());
            let end = text.floor_char_boundary(end);
            let mut line = 0;
            let mut column = 0;
            let mut chars = text[..end].chars().peekable();
            while let Some(ch) = chars.next() {
                match ch {
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                        line += 1;
                        column = 0;
                    }
                    '\n' | '\u{2028}' | '\u{2029}' => {
                        line += 1;
                        column = 0;
                    }
                    _ => column += ch.len_utf16() as u32,
                }
            }
            Position {
                byte: end as u32,
                line,
                column,
            }
        }
        Self {
            start: position(text, start),
            end: position(text, end),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub file: String,
    pub span: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    pub specifier: String,
    pub span: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedModule {
    pub source: Snapshot,
    pub declarations: bool,
    /// Module requests in authored order. Binding syntax remains in the unmodified source and statement spans.
    pub imports: Vec<Import>,
    pub statements: Vec<SourceSpan>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRequest {
    pub importer: String,
    pub specifier: String,
    pub span: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum PrepareResult {
    Pending {
        imports: Vec<ImportRequest>,
        modules: Vec<ParsedModule>,
    },
    Ready {
        modules: Vec<ParsedModule>,
        translation: TranslationPolicy,
    },
    Refused {
        diagnostics: Vec<Diagnostic>,
    },
}

/// An output artifact is independent of a particular game or text representation. Dialog models can feed a
/// binary writer or a text writer without making generated text an intermediate representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub identity: String,
    pub format: String,
    pub bytes: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineOrigin {
    pub artifact: String,
    pub line: u32,
    pub source: Option<DiagnosticLocation>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticLocation {
    pub file: String,
    pub span: SourceSpan,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum TransformResult {
    Success {
        artifacts: Vec<Artifact>,
        warnings: Vec<Diagnostic>,
        provenance: Vec<LineOrigin>,
    },
    Refused {
        diagnostics: Vec<Diagnostic>,
    },
}
