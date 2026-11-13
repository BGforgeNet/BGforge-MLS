//! Tolerant 2DA documents, installed lookups, editor spans and WeiDU token rows.

use crate::text_resource::{Diagnostic, Encoding, Position, Source, Span, whitespace};

/// The declarative syntax, consumer policies and conformance cases compiled into this library.
pub const SPEC: &str = include_str!("../spec/two-da.json");

/// Whole-file editor projection, without retaining a second copy of caller-owned source.
#[derive(Debug)]
pub struct Editor {
    /// Flat-ready semantic spans, in source order.
    pub tokens: Vec<[usize; 4]>,
    /// Recoverable source findings.
    pub diagnostics: Vec<Diagnostic>,
    /// Non-ASCII input bytes.
    pub non_ascii: usize,
}

/// Scans editor text once. Non-ASCII and lone-CR sources use the full coordinate map.
#[must_use]
pub fn editor(bytes: &[u8]) -> Editor {
    if !bytes.is_ascii() {
        let doc = decode(bytes, Encoding::Utf8, false);
        return Editor {
            tokens: doc.tokens(),
            diagnostics: doc.diagnostics,
            non_ascii: doc.source.non_ascii,
        };
    }
    let mut result = Editor {
        tokens: Vec::with_capacity(bytes.len() / 24),
        diagnostics: Vec::new(),
        non_ascii: 0,
    };
    let mut line_start = 0;
    let mut width = 0;
    let skip =
        bytes.get(..3).is_some_and(|s| s.eq_ignore_ascii_case(b"2DA")) && bytes.get(3).is_some_and(|b| ascii_blank(*b));
    for (line_index, line) in bytes.split(|c| *c == b'\n').enumerate() {
        let mut count = 0;
        let color = !(skip && line_index < 2) && !line.first().is_some_and(|c| matches!(c, b' ' | b'\t'));
        let mut cursor = 0;
        while cursor < line.len() {
            while cursor < line.len() && ascii_blank(line[cursor]) {
                if line[cursor] == b'\r' && cursor + 1 < line.len() {
                    let doc = decode(bytes, Encoding::Utf8, false);
                    return Editor {
                        tokens: doc.tokens(),
                        diagnostics: doc.diagnostics,
                        non_ascii: doc.source.non_ascii,
                    };
                }
                cursor += 1;
            }
            let start = cursor;
            while cursor < line.len() && !ascii_blank(line[cursor]) {
                cursor += 1;
            }
            if cursor == start {
                break;
            }
            if color && count > 0 {
                result.tokens.push([line_index, start, cursor - start, (count - 1) % 6]);
            }
            count += 1;
        }
        if line_index == 2 {
            width = count;
        }
        let finding = if line_index == 0 && !line.starts_with(b"2DA") {
            Some((
                "missing-signature",
                "Expected a 2DA signature; readable content remains available",
            ))
        } else if line_index > 2 && count > 0 && count != width + 1 {
            Some(("row-width", "Row cell count differs from the column header"))
        } else {
            None
        };
        if let Some((code, message)) = finding {
            let length = line.strip_suffix(b"\r").unwrap_or(line).len();
            result.diagnostics.push(Diagnostic {
                code,
                message: message.into(),
                span: Span {
                    start: Position {
                        line: line_index,
                        character: 0,
                    },
                    end: Position {
                        line: line_index,
                        character: length,
                    },
                    byte_start: line_start,
                    byte_end: line_start + length,
                },
            });
        }
        line_start += line.len() + 1;
    }
    result
}

/// A data row, with the implicit label kept separate from the named columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'a> {
    /// Row label, independent of its positional index.
    pub name: &'a str,
    /// All readable cells, including cells beyond the header width.
    pub cells: Vec<&'a str>,
}

/// The archive lookup view: three physical header lines, then nonempty rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table<'a> {
    /// Data columns, excluding the implicit row label.
    pub columns: Vec<&'a str>,
    /// Rows in source order, without blank lines.
    pub rows: Vec<Row<'a>>,
}

/// An opened source. Findings never discard source bytes or readable cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// Original bytes and decoded source positions.
    pub source: Source,
    /// Recoverable syntax and shape findings.
    pub diagnostics: Vec<Diagnostic>,
}

fn ascii_blank(c: u8) -> bool {
    c == b' ' || (b'\t'..=b'\r').contains(&c)
}

fn cell_count(line: &str, ascii: bool) -> usize {
    if !ascii {
        return line.split(whitespace).filter(|s| !s.is_empty()).count();
    }
    let mut count = 0;
    let mut previous = true;
    for c in line.bytes() {
        let blank = ascii_blank(c);
        count += usize::from(previous && !blank);
        previous = blank;
    }
    count
}

fn table_cells(line: &str, ascii: bool) -> Vec<&str> {
    if !ascii {
        return line.split(whitespace).filter(|cell| !cell.is_empty()).collect();
    }
    let bytes = line.as_bytes();
    let mut result = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        while cursor < bytes.len() && ascii_blank(bytes[cursor]) {
            cursor += 1;
        }
        let start = cursor;
        while cursor < bytes.len() && !ascii_blank(bytes[cursor]) {
            cursor += 1;
        }
        if cursor > start {
            result.push(&line[start..cursor]);
        }
    }
    result
}

/// Decode with the caller's existing encoding and encryption policy.
#[must_use]
pub fn decode(bytes: &[u8], encoding: Encoding, xor: bool) -> Document {
    let source = Source::decode(bytes, encoding, xor);
    let mut diagnostics = source.diagnostics();
    let mut lines = source.text.split_inclusive('\n');
    let signature = lines.next().unwrap_or("");
    if !signature.trim_start_matches('\u{feff}').starts_with("2DA") {
        diagnostics.push(Diagnostic {
            code: "missing-signature",
            message: "Expected a 2DA signature; readable content remains available".into(),
            span: source.span(0..signature.trim_end_matches(['\r', '\n']).len()),
        });
    }
    let default = lines.next().unwrap_or("");
    let columns = lines.next().unwrap_or("");
    let ascii = source.non_ascii == 0;
    let width = cell_count(columns, ascii);
    let mut offset = signature.len() + default.len() + columns.len();
    for line in lines {
        let count = cell_count(line, ascii);
        if count > 0 && count != width + 1 {
            diagnostics.push(Diagnostic {
                code: "row-width",
                message: "Row cell count differs from the column header".into(),
                span: source.span(offset..offset + line.trim_end_matches(['\r', '\n']).len()),
            });
        }
        offset += line.len();
    }
    Document { source, diagnostics }
}

impl Document {
    /// Archive columns and rows. Missing positional headers become empty lists.
    #[must_use]
    pub fn table(&self) -> Table<'_> {
        let mut lines = self.source.text.split('\n');
        lines.next();
        lines.next();
        let ascii = self.source.non_ascii == 0;
        let columns = table_cells(lines.next().unwrap_or(""), ascii);
        let rows = lines
            .filter_map(|line| {
                let mut cells = table_cells(line, ascii).into_iter();
                Some(Row {
                    name: cells.next()?,
                    cells: cells.collect(),
                })
            })
            .collect();
        Table { columns, rows }
    }

    /// Semantic cells as `[line, UTF-16 column, UTF-16 length, color column]`.
    /// Optional signature/default and ASCII-indented header lines are not colored.
    #[must_use]
    pub fn tokens(&self) -> Vec<[usize; 4]> {
        let text = self.source.text.strip_prefix('\u{feff}').unwrap_or(&self.source.text);
        let prefix = self.source.text.len() - text.len();
        let skip = usize::from(
            text.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("2DA"))
                && text[3..].chars().next().is_some_and(whitespace),
        ) * 2;
        let mut offset = prefix;
        let mut result = Vec::new();
        for (line_index, line) in text.split_inclusive('\n').enumerate() {
            if line_index >= skip && !line.starts_with([' ', '\t']) {
                if self.source.non_ascii == 0 && !line.trim_end_matches(['\r', '\n']).contains('\r') {
                    let position = self.source.span(offset..offset).start;
                    let mut start = None;
                    let mut column = 0;
                    for (i, c) in line.bytes().chain(std::iter::once(b' ')).enumerate() {
                        if ascii_blank(c) {
                            if let Some(at) = start.take() {
                                if column > 0 {
                                    result.push([position.line, position.character + at, i - at, (column - 1) % 6]);
                                }
                                column += 1;
                            }
                        } else if start.is_none() {
                            start = Some(i);
                        }
                    }
                    offset += line.len();
                    continue;
                }
                for (column, (start, cell)) in cells(line, whitespace).into_iter().skip(1).enumerate() {
                    let span = self.source.span(offset + start..offset + start + cell.len());
                    result.push([
                        span.start.line,
                        span.start.character,
                        cell.encode_utf16().count(),
                        column % 6,
                    ]);
                }
            }
            offset += line.len();
        }
        result
    }
}

/// WeiDU token rows: CR/LF runs are separators, not empty boundary fields.
/// Space-only lines still form zero-column rows when the minimum permits them.
#[must_use]
pub fn entries(text: &str, min_columns: usize) -> Vec<Vec<&str>> {
    text.split(['\r', '\n'])
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split([' ', '\t'])
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|row| row.len() >= min_columns)
        .collect()
}

fn cells(line: &str, separator: fn(char) -> bool) -> Vec<(usize, &str)> {
    let mut result = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        if separator(c) {
            if let Some(at) = start.take() {
                result.push((at, &line[at..i]));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(at) = start {
        result.push((at, &line[at..]));
    }
    result
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn physical_lines(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' || bytes[i] == b'\n' {
            result.push(text[start..i].trim_end_matches(blank));
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    result.push(text[start..].trim_end_matches(blank));
    if result.last() == Some(&"") {
        result.pop();
    }
    result
}

#[derive(Debug)]
struct FormatRow<'a> {
    label: &'a str,
    values: Vec<&'a str>,
    rest: &'a str,
}

fn format_row(line: &str, limit: usize) -> FormatRow<'_> {
    let mut tokens = cells(line, blank).into_iter();
    let label = if line.starts_with([' ', '\t']) {
        ""
    } else {
        tokens.next().map_or("", |(_, t)| t)
    };
    let tokens: Vec<_> = tokens.collect();
    if tokens.len() > limit {
        FormatRow {
            label,
            values: tokens[..limit - 1].iter().map(|(_, t)| *t).collect(),
            rest: &line[tokens[limit - 1].0..],
        }
    } else {
        FormatRow {
            label,
            values: tokens.iter().map(|(_, t)| *t).collect(),
            rest: "",
        }
    }
}

/// A strict formatting result. Refusals retain the original decoded text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    /// Safe formatted text, or the input unchanged on refusal.
    pub text: String,
    /// A refused transformation's reason.
    pub warning: Option<&'static str>,
}

fn padded(output: &mut String, text: &str, width: usize) {
    output.push_str(text);
    output.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(text.encode_utf16().count()),
    ));
}

/// Aligns cells without changing the engine's final-cell remainder or token order.
/// Encrypted decoded text cannot be written through this UTF-8 formatter.
#[must_use]
pub fn format(raw: &str) -> Formatted {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if text.starts_with("\u{ff}\u{ff}") || text.starts_with("\u{fffd}\u{fffd}") {
        return Formatted {
            text: raw.into(),
            warning: Some("2DA formatter: encrypted file, skipping"),
        };
    }
    let lines = physical_lines(text);
    let mut names_line = 2;
    while lines.get(names_line).is_some_and(|line| line.starts_with('#')) {
        names_line += 1;
    }
    let columns = cells(lines.get(names_line).copied().unwrap_or(""), blank).len();
    let limit = if columns == 0 { usize::MAX } else { columns.max(2) };
    let first = lines.first().copied().unwrap_or("");
    let signature =
        first.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("2DA")) && first[3..].starts_with([' ', '\t']);
    let mut cursor = if signature { 2.min(lines.len()) } else { 0 };
    let mut blanks = 0;
    let mut names = Vec::new();
    while let Some(line) = lines.get(cursor) {
        if line.is_empty() {
            if cursor <= names_line {
                blanks += 1;
            }
            cursor += 1;
            continue;
        }
        if line.starts_with([' ', '\t']) {
            names = cells(line, blank).into_iter().map(|(_, t)| t).collect();
            cursor += 1;
        }
        break;
    }
    let mut body = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(cursor) {
        if !line.is_empty() {
            body.push(Some(format_row(line, limit)));
        } else if i <= names_line {
            body.push(None);
        }
    }
    if !signature && names.is_empty() && body.iter().all(Option::is_none) {
        return Formatted {
            text: raw.into(),
            warning: None,
        };
    }
    let rows: Vec<_> = body.iter().flatten().collect();
    let label_width = rows
        .iter()
        .map(|row| row.label.encode_utf16().count())
        .max()
        .unwrap_or(0);
    let count = rows
        .iter()
        .map(|row| row.values.len())
        .max()
        .unwrap_or(0)
        .max(names.len());
    let widths: Vec<_> = (0..count)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.values.get(column))
                .chain(names.get(column))
                .map(|v| v.encode_utf16().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut output = Vec::new();
    if signature {
        output.push(
            cells(first, blank)
                .into_iter()
                .map(|(_, t)| t)
                .collect::<Vec<_>>()
                .join(" "),
        );
        if let Some(default) = lines.get(1) {
            output.push((*default).into());
        }
    }
    output.extend(std::iter::repeat_n(String::new(), blanks));
    if !names.is_empty() {
        let mut line = " ".repeat(label_width + 4);
        for (i, name) in names.iter().enumerate() {
            padded(&mut line, name, widths[i] + 4);
        }
        output.push(line.trim_end_matches(blank).into());
    }
    for row in body {
        let mut line = String::new();
        if let Some(row) = row {
            padded(&mut line, row.label, label_width + 4);
            for (i, value) in row.values.iter().enumerate() {
                padded(&mut line, value, widths[i] + 4);
            }
            line.push_str(row.rest);
        }
        output.push(line.trim_end_matches(blank).into());
    }
    let formatted = output.join("\n") + "\n";
    let tokens = |s: &str| {
        physical_lines(s)
            .iter()
            .flat_map(|line| cells(line, blank).into_iter().map(|(_, t)| t))
            .collect::<Vec<_>>()
            .join("\0")
    };
    if tokens(text) != tokens(&formatted) {
        return Formatted {
            text: raw.into(),
            warning: Some("2DA formatter: token mismatch after formatting, skipping"),
        };
    }
    Formatted {
        text: formatted,
        warning: None,
    }
}
