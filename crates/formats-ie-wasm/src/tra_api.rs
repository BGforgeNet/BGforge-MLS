//! TRA whole-file source-range transport. Display strings are sliced in the host.

use formats_ie::{
    store::Failure,
    tra::{
        self, Coordinates, Document,
        write::{self, Piece},
    },
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Profile {
    Index,
    Document,
    Installer,
    Editor,
    Compare,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Read {
    format: &'static str,
    spec_version: u32,
    entries: Vec<Vec<usize>>,
    unclosed_at: Option<usize>,
    diagnostics: Vec<Finding>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    details: Vec<Detail>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    installer: Vec<(String, usize, usize)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison: Option<Vec<(u8, usize, usize)>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Detail {
    kind: &'static str,
    end: usize,
    female: Option<(usize, usize)>,
    female_parts: Vec<(usize, usize)>,
    sounds: Vec<(usize, usize)>,
}

#[derive(Debug, Serialize)]
struct Finding {
    code: &'static str,
    severity: &'static str,
    message: &'static str,
    start: usize,
    end: usize,
    span: Span,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Span {
    start: Position,
    end: Position,
    byte_start: usize,
    byte_end: usize,
}

#[derive(Debug, Serialize)]
struct Position {
    line: usize,
    character: usize,
}

fn project(doc: &Document<'_>, profile: Profile) -> Read {
    let coordinates = Coordinates::new(doc.text);
    let map = |r: &std::ops::Range<usize>| (coordinates.offset(r.start), coordinates.offset(r.end));
    let mut result = Read {
        format: "tra",
        spec_version: 1,
        entries: Vec::new(),
        unclosed_at: doc.unclosed_at.map(|at| coordinates.offset(at)),
        diagnostics: doc
            .diagnostics
            .iter()
            .map(|d| {
                let (start, end) = map(&d.range);
                let (line, character) = coordinates.position(d.range.start);
                let (end_line, end_character) = coordinates.position(d.range.end);
                Finding {
                    code: d.code,
                    severity: "warning",
                    message: d.message,
                    start,
                    end,
                    span: Span {
                        start: Position { line, character },
                        end: Position {
                            line: end_line,
                            character: end_character,
                        },
                        byte_start: d.range.start,
                        byte_end: d.range.end,
                    },
                }
            })
            .collect(),
        details: Vec::new(),
        installer: Vec::new(),
        error: None,
        comparison: None,
    };
    if matches!(profile, Profile::Installer) {
        match tra::installer::read(doc.text, false) {
            Ok(entries) => {
                result.installer = entries
                    .into_iter()
                    .map(|e| {
                        let (start, end) = map(&e.range);
                        (e.key, start, end)
                    })
                    .collect()
            }
            Err(error) => result.error = Some(error.to_string()),
        }
        return result;
    }
    for entry in &doc.entries {
        let (ks, ke) = map(&entry.key);
        let (start, end) = map(&entry.range);
        let (vs, ve) = map(&entry.value.range);
        let (rs, re) = entry.reference.as_ref().map_or((0, 0), map);
        let mut row = vec![ks, ke, start, end, vs, ve, rs, re];
        for part in doc.entries[entry.resolved].value.parts.iter() {
            let (start, end) = map(part);
            row.extend([start, end]);
        }
        result.entries.push(row);
        if matches!(profile, Profile::Document) {
            result.details.push(Detail {
                kind: match entry.kind {
                    tra::Kind::Text => "text",
                    tra::Kind::Tlk => "tlk",
                    tra::Kind::Reference => "reference",
                    tra::Kind::At => "at",
                },
                end: coordinates.offset(entry.end),
                female: entry.female.as_ref().map(|v| map(&v.range)),
                female_parts: entry
                    .female
                    .as_ref()
                    .map_or_else(Vec::new, |v| v.parts.iter().map(map).collect()),
                sounds: entry.sounds.iter().map(map).collect(),
            });
        }
    }
    result
}

pub(super) fn read(bytes: &[u8], profile: Profile) -> Result<Vec<u8>, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|e| Failure::BadInput(format!("TRA transport is not UTF-8: {e}")))?;
    if matches!(profile, Profile::Index) {
        return index(text);
    }
    if matches!(profile, Profile::Compare) {
        let mut result = project(&Document::index(""), Profile::Document);
        let coordinates = Coordinates::new(text);
        result.comparison = Some(
            tra::comparison(text)
                .into_iter()
                .map(|fragment| {
                    let (kind, range) = match fragment {
                        tra::ComparisonFragment::Code(r) => (0, r),
                        tra::ComparisonFragment::String(r) => (1, r),
                        tra::ComparisonFragment::Comment(r) => (2, r),
                    };
                    (kind, coordinates.offset(range.start), coordinates.offset(range.end))
                })
                .collect(),
        );
        return super::json(&result);
    }
    super::json(&project(&Document::read(text), profile))
}

fn index(text: &str) -> Result<Vec<u8>, Failure> {
    let doc = Document::index(text);
    let coordinates = Coordinates::new(text);
    let mut out = Vec::with_capacity(doc.entries.len().saturating_mul(60));
    let mut put = |value: usize| -> Result<(), Failure> {
        let value =
            u32::try_from(value).map_err(|_| Failure::BadInput("TRA source exceeds the 32-bit transport".into()))?;
        out.extend(value.to_le_bytes());
        Ok(())
    };
    put(doc.entries.len())?;
    put(doc.unclosed_at.map_or(u32::MAX as usize, |at| coordinates.offset(at)))?;
    for entry in &doc.entries {
        let parts = &doc.entries[entry.resolved].value.parts;
        put(12 + parts.len() * 2)?;
        for at in [
            entry.key.start,
            entry.key.end,
            entry.range.start,
            entry.range.end,
            entry.value.range.start,
            entry.value.range.end,
            entry.reference.as_ref().map_or(0, |r| r.start),
            entry.reference.as_ref().map_or(0, |r| r.end),
        ] {
            put(coordinates.offset(at))?;
        }
        let (line, column) = coordinates.position(entry.range.start);
        let (end_line, end_column) = coordinates.position(entry.range.end);
        for value in [line, column, end_line, end_column] {
            put(value)?;
        }
        for part in parts.iter() {
            put(coordinates.offset(part.start))?;
            put(coordinates.offset(part.end))?;
        }
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    pieces: Vec<[usize; 3]>,
    literals: Vec<String>,
    diagnostics: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<Read>,
}

fn plan(text: &str, plan: write::Plan) -> Plan {
    let coords = Coordinates::new(text);
    let mut result = Plan {
        pieces: Vec::new(),
        literals: Vec::new(),
        diagnostics: Vec::new(),
        warning: None,
        error: None,
        index: None,
    };
    for piece in plan.pieces {
        result.pieces.push(match piece {
            Piece::Copy(r) => [0, coords.offset(r.start), coords.offset(r.end)],
            Piece::Literal(s) => {
                let index = result.literals.len();
                result.literals.push(s);
                [1, index, 0]
            }
            Piece::Message(index) => [2, index, 0],
            Piece::Key(index) => [3, index, 0],
        });
    }
    result
}

pub(super) fn format(bytes: &[u8]) -> Result<Vec<u8>, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|e| Failure::BadInput(format!("TRA transport is not UTF-8: {e}")))?;
    let (output, warning) = write::format(text);
    let mut result = plan(text, output);
    result.warning = warning;
    super::json(&result)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    mode: Mode,
    messages: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Rewrite,
    Append,
    Update,
}

pub(super) fn edit(bytes: &[u8], options: &[u8]) -> Result<Vec<u8>, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|e| Failure::BadInput(format!("TRA transport is not UTF-8: {e}")))?;
    let options: Edit = super::parse(options, "TRA edit options")?;
    let messages: Vec<(&str, &str)> = options.messages.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mode = match options.mode {
        Mode::Rewrite => write::Mode::Rewrite,
        Mode::Append => write::Mode::Append,
        Mode::Update => write::Mode::Update,
    };
    let result = match write::edit(text, &messages, mode) {
        Ok(output) => {
            let updated = output.render(text, &messages);
            let index = project(&Document::index(&updated), Profile::Index);
            let mut result = plan(text, output);
            result.index = Some(index);
            result
        }
        Err(error) => Plan {
            pieces: Vec::new(),
            literals: Vec::new(),
            diagnostics: Vec::new(),
            warning: None,
            error: Some(error.to_string()),
            index: None,
        },
    };
    super::json(&result)
}
