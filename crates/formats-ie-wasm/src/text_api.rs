//! Whole-file text projections at the host boundary.
use formats_ie::store::Failure;
use formats_ie::{ids, text_resource};
use serde::{Deserialize, Serialize, Serializer};

#[derive(Debug, Deserialize)]
#[serde(tag = "format", deny_unknown_fields)]
enum Options {
    #[serde(rename = "ids")]
    Ids { profile: IdsProfile },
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
    }
}
