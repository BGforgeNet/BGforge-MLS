//! Whole-file text projections at the host boundary.

use formats_ie::store::Failure;
use formats_ie::{ids, text_resource, two_da};
use serde::{Deserialize, Serialize, Serializer, ser::SerializeSeq};

#[derive(Debug, Deserialize)]
#[serde(tag = "format", deny_unknown_fields)]
enum Options {
    #[serde(rename = "tra", rename_all = "camelCase")]
    Tra {
        profile: super::tra_api::Profile,
        #[serde(default)]
        #[serde(rename = "hasLoneSurrogate")]
        _has_lone_surrogate: bool,
    },
    #[serde(rename = "ids")]
    Ids { profile: IdsProfile },
    #[serde(rename = "2da", rename_all = "camelCase")]
    TwoDa {
        profile: TwoDaProfile,
        #[serde(default)]
        min_columns: usize,
        #[serde(default)]
        has_lone_surrogate: bool,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TwoDaProfile {
    Archive,
    Editor,
    Installer,
}

#[derive(Debug, Serialize)]
struct WireRow<'a> {
    name: &'a str,
    cells: Vec<&'a str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReadTwoDa<'a> {
    format: &'static str,
    spec_version: u32,
    source: WireSource,
    columns: Vec<&'a str>,
    rows: Vec<WireRow<'a>>,
    tokens: TokenRows,
    entries: Vec<Vec<&'a str>>,
    diagnostics: Vec<WireDiagnostic<'a>>,
}

#[derive(Debug)]
struct TokenRows(Vec<[usize; 4]>);

impl Serialize for TokenRows {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(None)?;
        let mut start = 0;
        while start < self.0.len() {
            let mut end = start + 1;
            while end < self.0.len()
                && self.0[end][0] == self.0[start][0]
                && self.0[end][3] == (self.0[end - 1][3] + 1) % 6
            {
                end += 1;
            }
            sequence.serialize_element(&TokenRow(&self.0[start..end]))?;
            start = end;
        }
        sequence.end()
    }
}

struct TokenRow<'a>(&'a [[usize; 4]]);

impl Serialize for TokenRow<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(Some(2 + self.0.len() * 2))?;
        if let Some(first) = self.0.first() {
            sequence.serialize_element(&first[0])?;
            sequence.serialize_element(&first[3])?;
        }
        for token in self.0 {
            sequence.serialize_element(&token[1])?;
            sequence.serialize_element(&token[2])?;
        }
        sequence.end()
    }
}

#[derive(Debug, Serialize)]
struct FormatTwoDa<'a> {
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<&'a str>,
    diagnostics: Vec<WireDiagnostic<'a>>,
}

fn lone_surrogate(doc: &mut two_da::Document, present: bool) {
    if present {
        doc.diagnostics.push(text_resource::Diagnostic {
            code: "invalid-surrogate",
            message: "Unpaired UTF-16 surrogate cannot be represented in UTF-8".into(),
            span: doc.source.span(0..doc.source.text.len()),
        });
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum IdsProfile {
    Archive,
    Animation,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReadIds<'a> {
    format: &'static str,
    spec_version: u32,
    source: WireSource,
    values: Vec<Number>,
    names: Vec<&'a str>,
    diagnostics: Vec<WireDiagnostic<'a>>,
}

#[derive(Debug)]
struct Number(f64);

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.abs() <= 9_007_199_254_740_991.0 {
            // IDS values are finite integers; this bound fits i64 and preserves the exact JS value.
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSource {
    encoding: &'static str,
    encrypted: bool,
    non_ascii: usize,
}

#[derive(Debug, Serialize)]
struct WireDiagnostic<'a> {
    severity: &'static str,
    code: &'static str,
    message: &'a str,
    span: WireSpan,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSpan {
    start: WirePosition,
    end: WirePosition,
    byte_start: usize,
    byte_end: usize,
}

#[derive(Debug, Serialize)]
struct WirePosition {
    line: usize,
    character: usize,
}

impl<'a> From<&'a text_resource::Diagnostic> for WireDiagnostic<'a> {
    fn from(diagnostic: &'a text_resource::Diagnostic) -> Self {
        WireDiagnostic {
            severity: "warning",
            code: diagnostic.code,
            message: &diagnostic.message,
            span: WireSpan {
                start: WirePosition {
                    line: diagnostic.span.start.line,
                    character: diagnostic.span.start.character,
                },
                end: WirePosition {
                    line: diagnostic.span.end.line,
                    character: diagnostic.span.end.character,
                },
                byte_start: diagnostic.span.byte_start,
                byte_end: diagnostic.span.byte_end,
            },
        }
    }
}

pub(super) fn read(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let options: Options = super::parse(options, "text options")?;
    match options {
        Options::Tra { profile, .. } => super::tra_api::read(bytes, profile),
        Options::Ids { profile } => {
            let profile = match profile {
                IdsProfile::Archive => ids::Profile::Archive,
                IdsProfile::Animation => ids::Profile::Animation,
            };
            let doc = ids::decode(bytes, profile);
            super::json(&ReadIds {
                format: "ids",
                spec_version: 1,
                source: WireSource {
                    encoding: "windows-1252",
                    encrypted: doc.source.encrypted,
                    non_ascii: doc.source.non_ascii,
                },
                values: doc.entries.iter().map(|entry| Number(entry.value)).collect(),
                names: doc.entries.iter().map(|entry| doc.name(entry)).collect(),
                diagnostics: doc.diagnostics.iter().map(WireDiagnostic::from).collect(),
            })
        }
        Options::TwoDa {
            profile,
            min_columns,
            has_lone_surrogate,
        } => {
            if matches!(profile, TwoDaProfile::Editor) && !has_lone_surrogate {
                let editor = two_da::editor(bytes);
                return super::json(&ReadTwoDa {
                    format: "2da",
                    spec_version: 1,
                    source: WireSource {
                        encoding: "utf-8",
                        encrypted: false,
                        non_ascii: editor.non_ascii,
                    },
                    columns: Vec::new(),
                    rows: Vec::new(),
                    entries: Vec::new(),
                    tokens: TokenRows(editor.tokens),
                    diagnostics: editor.diagnostics.iter().map(WireDiagnostic::from).collect(),
                });
            }
            let archive = matches!(profile, TwoDaProfile::Archive);
            let mut doc = two_da::decode(
                bytes,
                if archive {
                    text_resource::Encoding::Windows1252
                } else {
                    text_resource::Encoding::Utf8
                },
                archive,
            );
            lone_surrogate(&mut doc, has_lone_surrogate);
            let table = if archive {
                doc.table()
            } else {
                two_da::Table {
                    columns: Vec::new(),
                    rows: Vec::new(),
                }
            };
            super::json(&ReadTwoDa {
                format: "2da",
                spec_version: 1,
                source: WireSource {
                    encoding: if archive { "windows-1252" } else { "utf-8" },
                    encrypted: doc.source.encrypted,
                    non_ascii: doc.source.non_ascii,
                },
                columns: table.columns,
                rows: table
                    .rows
                    .into_iter()
                    .map(|row| WireRow {
                        name: row.name,
                        cells: row.cells,
                    })
                    .collect(),
                tokens: TokenRows(if matches!(profile, TwoDaProfile::Editor) {
                    doc.tokens()
                } else {
                    Vec::new()
                }),
                entries: if matches!(profile, TwoDaProfile::Installer) {
                    two_da::entries(&doc.source.text, min_columns)
                } else {
                    Vec::new()
                },
                diagnostics: doc.diagnostics.iter().map(WireDiagnostic::from).collect(),
            })
        }
    }
}

pub(super) fn format(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let options: Options = super::parse(options, "text options")?;
    if let Options::Tra { profile, .. } = &options {
        return match profile {
            super::tra_api::Profile::Editor => super::tra_api::format(bytes),
            super::tra_api::Profile::Index
            | super::tra_api::Profile::Document
            | super::tra_api::Profile::Installer
            | super::tra_api::Profile::Compare => {
                Err(Failure::BadInput("TRA formatting requires the editor profile".into()))
            }
        };
    }
    let Options::TwoDa {
        profile: TwoDaProfile::Editor,
        has_lone_surrogate,
        ..
    } = options
    else {
        return Err(Failure::BadInput("Formatting requires the 2DA editor profile".into()));
    };
    let mut doc = two_da::decode(bytes, text_resource::Encoding::Utf8, false);
    lone_surrogate(&mut doc, has_lone_surrogate);
    let formatted = if has_lone_surrogate || doc.source.invalid_encoding {
        two_da::Formatted {
            text: doc.source.text.clone(),
            warning: Some("2DA formatter: invalid text encoding, skipping"),
        }
    } else {
        two_da::format(&doc.source.text)
    };
    super::json(&FormatTwoDa {
        text: &formatted.text,
        warning: formatted.warning,
        diagnostics: doc.diagnostics.iter().map(WireDiagnostic::from).collect(),
    })
}
