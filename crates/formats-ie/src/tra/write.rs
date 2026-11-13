//! Formatting and surgical writes expressed as source copies and ASCII literals.

use super::{Document, block, number, piece, ws};
use std::collections::HashSet;
use std::ops::Range;

/// An unsafe surgical write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Appended text would be swallowed by an unclosed construct.
    Unclosed {
        /// One-based line of the unclosed construct.
        line: usize,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unclosed { line } => write!(
                f,
                "line {line} opens a string or comment that never closes; close it before adding entries"
            ),
        }
    }
}
impl std::error::Error for Error {}

/// One output fragment. Host strings remain with their decoder and retain their exact code units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Original source bytes.
    Copy(Range<usize>),
    /// Generated syntax or whitespace.
    Literal(String),
    /// Replacement text by input order.
    Message(usize),
    /// Replacement key by input order.
    Key(usize),
}

/// One whole-file write plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Ordered output fragments.
    pub pieces: Vec<Piece>,
}

impl Plan {
    /// Assemble in a native caller; JS instead slices its unchanged original source.
    #[must_use]
    pub fn render(&self, text: &str, messages: &[(&str, &str)]) -> String {
        self.pieces
            .iter()
            .map(|p| match p {
                Piece::Copy(r) => &text[r.clone()],
                Piece::Literal(s) => s,
                Piece::Message(i) => messages[*i].1,
                Piece::Key(i) => messages[*i].0,
            })
            .collect()
    }
    fn copy(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        if let Some(Piece::Copy(last)) = self.pieces.last_mut()
            && last.end == range.start
        {
            last.end = range.end;
            return;
        }
        self.pieces.push(Piece::Copy(range));
    }
    fn literal(&mut self, text: &str) {
        self.pieces.push(Piece::Literal(text.into()));
    }
    fn trim(&mut self, text: &str) {
        while let Some(last) = self.pieces.last_mut() {
            let empty = match last {
                Piece::Copy(r) => {
                    while r.end > r.start && ws(text.as_bytes()[r.end - 1]) {
                        r.end -= 1;
                    }
                    r.start == r.end
                }
                Piece::Literal(s) => {
                    s.truncate(s.trim_end_matches([' ', '\t', '\r', '\n']).len());
                    s.is_empty()
                }
                Piece::Message(_) | Piece::Key(_) => false,
            };
            if !empty {
                break;
            }
            self.pieces.pop();
        }
    }
}

/// Which surgical operations to perform together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Replace all existing matching male values.
    Rewrite,
    /// Append only absent keys.
    Append,
    /// Rewrite then append, matching dialog save.
    Update,
}

fn delimiter<'a>(text: &str, preferred: &'a str) -> &'a str {
    [preferred, "~", "\"", "%", "~~~~~"]
        .into_iter()
        .find(|d| !text.contains(d))
        .unwrap_or("~~~~~")
}

/// Plan replacements and additions without changing other bytes.
///
/// # Errors
/// An addition would be swallowed by an unclosed string or comment.
pub fn edit(text: &str, messages: &[(&str, &str)], mode: Mode) -> Result<Plan, Error> {
    let doc = Document::index(text);
    let mut plan = Plan::default();
    let mut at = 0;
    if mode != Mode::Append {
        for entry in &doc.entries {
            let Some(index) = messages.iter().position(|&(key, _)| key == &text[entry.key.clone()]) else {
                continue;
            };
            plan.copy(at..entry.value.range.start);
            let old = &text[entry.value.range.clone()];
            let preferred = if old.starts_with("~~~~~") {
                "~~~~~"
            } else if old.starts_with('"') {
                "\""
            } else if old.starts_with('%') {
                "%"
            } else {
                "~"
            };
            let delim = delimiter(messages[index].1, preferred);
            plan.literal(delim);
            plan.pieces.push(Piece::Message(index));
            plan.literal(delim);
            at = entry.value.range.end;
        }
    }
    plan.copy(at..text.len());
    if mode != Mode::Rewrite {
        let updated = plan.render(text, messages);
        let found = Document::index(&updated);
        let present: HashSet<&str> = found.entries.iter().map(|e| &updated[e.key.clone()]).collect();
        let additions: Vec<usize> = messages
            .iter()
            .enumerate()
            .filter_map(|(i, (key, _))| (!present.contains(key)).then_some(i))
            .collect();
        if !additions.is_empty() {
            if let Some(at) = found.unclosed_at {
                let line = updated[..at].bytes().filter(|&b| b == b'\n').count() + 1;
                return Err(Error::Unclosed { line });
            }
            if !updated.is_empty() && !updated.ends_with('\n') {
                plan.literal("\n");
            }
            for index in additions {
                let delim = delimiter(messages[index].1, "~");
                plan.literal("@");
                plan.pieces.push(Piece::Key(index));
                plan.literal(" = ");
                plan.literal(delim);
                plan.pieces.push(Piece::Message(index));
                plan.literal(delim);
                plan.literal("\n");
            }
        }
    }
    Ok(plan)
}

fn prefix(text: &str, at: usize, end: usize) -> Option<(Range<usize>, usize)> {
    if text.as_bytes().get(at) != Some(&b'@') {
        return None;
    }
    let mut i = at + 1;
    while i < end && ws(text.as_bytes()[i]) {
        i += 1;
    }
    let key = number(text, i.saturating_sub(1), false)?;
    if key.end > end {
        return None;
    }
    i = key.end;
    while i < end && ws(text.as_bytes()[i]) {
        i += 1;
    }
    if text.as_bytes().get(i) != Some(&b'=') || i >= end {
        return None;
    }
    i += 1;
    while i < end && ws(text.as_bytes()[i]) {
        i += 1;
    }
    Some((key, i))
}

fn line(text: &str, at: usize) -> (Plan, usize) {
    let mut out = Plan::default();
    let physical = at + text[at..].find('\n').unwrap_or(text.len() - at);
    if text[at..].starts_with("//") || text[at..].starts_with("/*") {
        let comment_end = if text[at..].starts_with("/*") {
            block(text, at, false).0
        } else {
            at
        };
        let end = comment_end + text[comment_end..].find('\n').unwrap_or(text.len() - comment_end);
        let mut start = at;
        for (offset, _) in text[at..end].match_indices('\n') {
            let stop = at + offset;
            let mut part = Plan::default();
            part.copy(start..stop);
            part.trim(text);
            out.pieces.extend(part.pieces);
            out.literal("\n");
            start = stop + 1;
        }
        let mut part = Plan::default();
        part.copy(start..end);
        part.trim(text);
        out.pieces.extend(part.pieces);
        if end == text.len() {
            out.trim(text);
        }
        return (out, end + usize::from(end < text.len()));
    }
    let Some((key, mut i)) = prefix(text, at, physical) else {
        out.copy(at..physical);
        out.trim(text);
        return (out, physical + usize::from(physical < text.len()));
    };
    out.literal("@");
    out.copy(key);
    out.literal(" = ");
    let mut flush = i;
    while i < text.len() {
        if text[i..].starts_with("//") {
            i += text[i..].find('\n').unwrap_or(text.len() - i);
        } else if text[i..].starts_with("/*") {
            i = block(text, i, false).0;
        } else if matches!(text.as_bytes()[i], b'~' | b'"' | b'%') {
            out.copy(flush..i);
            let end = piece(text, i, false).map_or(text.len(), |(_, end, _)| end);
            out.copy(i..end);
            i = end;
            flush = i;
        } else if text.as_bytes()[i] == b'\n' {
            break;
        } else {
            i += text[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    let mut tail = Plan::default();
    tail.copy(flush..i);
    tail.trim(text);
    out.pieces.extend(tail.pieces);
    out.trim(text);
    (out, i + usize::from(i < text.len()))
}

fn numbers(text: &str) -> Vec<&str> {
    text.char_indices()
        .filter_map(|(at, c)| {
            if c != '@' || (at != 0 && !text[..at].ends_with(['\n', '\r', '\u{2028}', '\u{2029}'])) {
                return None;
            }
            prefix(text, at, text.len()).map(|(key, _)| &text[key])
        })
        .collect()
}

/// Format with the existing prefix, whitespace and entry-number safety policy.
#[must_use]
pub fn format(text: &str) -> (Plan, Option<&'static str>) {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    if start == text.len() {
        return (
            Plan {
                pieces: vec![Piece::Copy(0..text.len())],
            },
            None,
        );
    }
    let mut plan = Plan::default();
    let mut i = start;
    let mut previous_empty = false;
    while i < text.len() {
        let (part, next) = line(text, i);
        let empty = part.pieces.is_empty();
        if !(empty && previous_empty) {
            plan.pieces.extend(part.pieces);
            plan.literal("\n");
        }
        previous_empty = empty;
        i = next;
    }
    if numbers(&text[start..]) != numbers(&plan.render(text, &[])) {
        return (
            Plan {
                pieces: vec![Piece::Copy(0..text.len())],
            },
            Some("TRA formatter: entry number mismatch after formatting, skipping"),
        );
    }
    (plan, None)
}
