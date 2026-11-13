//! Lossless TRA entry views. The committed grammar defines syntax; these views retain index recovery policy.

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;

pub mod installer;
pub mod write;

/// An entry's male value form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One string or concatenated strings.
    Text,
    /// A TLK string number.
    Tlk,
    /// Another entry's lexical key.
    Reference,
    /// A symbolic string reference.
    At,
}

/// Most values have one source slice; only concatenation needs an allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parts {
    /// One literal or reference.
    Single(Range<usize>),
    /// Concatenated literal contents.
    Multiple(Vec<Range<usize>>),
}

impl Parts {
    /// Source content slices.
    pub fn iter(&self) -> std::slice::Iter<'_, Range<usize>> {
        match self {
            Self::Single(range) => std::slice::from_ref(range).iter(),
            Self::Multiple(parts) => parts.iter(),
        }
    }
    /// Number of source slices.
    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().len()
    }
    /// A value always contains at least one content slice, possibly empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn push(&mut self, range: Range<usize>) {
        match self {
            Self::Single(first) => *self = Self::Multiple(vec![first.clone(), range]),
            Self::Multiple(parts) => parts.push(range),
        }
    }
}

/// A string value, with trivia excluded from its content parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    /// Delimiters and concatenation included.
    pub range: Range<usize>,
    /// Content slices in source order.
    pub parts: Parts,
}

/// An ordered entry; all internal ranges address UTF-8 source bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Number as spelled, without the at sign.
    pub key: Range<usize>,
    /// From the at sign through the male value, matching the index's range.
    pub range: Range<usize>,
    /// Male value, including delimiters.
    pub value: Value,
    /// Value interpretation.
    pub kind: Kind,
    /// Lexical reference target, when present.
    pub reference: Option<Range<usize>>,
    /// Female value, when readable.
    pub female: Option<Value>,
    /// Bracketed male/female sound references.
    pub sounds: Vec<Range<usize>>,
    /// Complete syntactic entry extent.
    pub end: usize,
    /// Entry supplying the resolved text, or this entry if resolution fails.
    pub resolved: usize,
}

/// A recoverable finding; it is not a replacement for grammar diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable finding code.
    pub code: &'static str,
    /// Offending source bytes.
    pub range: Range<usize>,
    /// Explanation for a caller inspecting the document findings.
    pub message: &'static str,
}

/// Source and readable entries, even beside incomplete content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document<'a> {
    findings: bool,
    /// Unchanged source, decoded by the caller.
    pub text: &'a str,
    /// Every readable entry in source order.
    pub entries: Vec<Entry>,
    /// First unclosed construct encountered by the index scan.
    pub unclosed_at: Option<usize>,
    /// Findings beside readable content.
    pub diagnostics: Vec<Diagnostic>,
}

fn ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}
fn word_start(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}
fn word(c: u8) -> bool {
    word_start(c) || matches!(c, b'#' | b'.' | b'-')
}

fn number(text: &str, at: usize, gap: bool) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let mut i = at + 1;
    if gap {
        while matches!(bytes.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
    }
    let start = i;
    if bytes.get(i) == Some(&b'-') {
        i += 1;
    }
    let digits = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    (i > digits).then_some(start..i)
}

fn whitespace<const GRAMMAR: bool>(text: &str, mut i: usize) -> usize {
    while text
        .as_bytes()
        .get(i)
        .is_some_and(|c| ws(*c) || (GRAMMAR && matches!(*c, 11 | 12)))
    {
        i += 1;
    }
    i
}

fn fallback(text: &str, from: usize) -> usize {
    for (offset, _) in text[from..].match_indices('\n') {
        let newline = from + offset;
        let at = newline + 1;
        if text.as_bytes().get(at) != Some(&b'@') {
            continue;
        }
        let Some(key) = number(text, at, false) else {
            continue;
        };
        let mut end = key.end;
        while matches!(text.as_bytes().get(end), Some(b' ' | b'\t')) {
            end += 1;
        }
        if text[end..].starts_with('=') && !text[end..].starts_with("==") {
            return if newline > from { newline } else { newline + 1 };
        }
    }
    text.len()
}

fn block(text: &str, at: usize, recover: bool) -> (usize, bool) {
    let bytes = text.as_bytes();
    let mut depth = 1;
    let mut i = at + 2;
    while i + 1 < bytes.len() {
        if &bytes[i..i + 2] == b"/*" {
            depth += 1;
            i += 2;
        } else if &bytes[i..i + 2] == b"*/" {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return (i, true);
            }
        } else {
            i += 1;
        }
    }
    (if recover { fallback(text, at + 2) } else { text.len() }, false)
}

fn trivia<const GRAMMAR: bool>(text: &str, mut i: usize) -> usize {
    loop {
        i = whitespace::<GRAMMAR>(text, i);
        if text[i..].starts_with("//") {
            i = text[i..].find('\n').map_or(text.len(), |n| i + n);
        } else if text[i..].starts_with("/*") {
            i = block(text, i, true).0;
        } else {
            return i;
        }
    }
}

fn piece(text: &str, at: usize, recover: bool) -> Option<(Range<usize>, usize, bool)> {
    let &first = text.as_bytes().get(at)?;
    let delimiter = match first {
        b'~' if text[at..].starts_with("~~~~~") => "~~~~~",
        b'~' => "~",
        b'"' => "\"",
        b'%' => "%",
        c if word_start(c) => {
            let mut end = at + 1;
            while text.as_bytes().get(end).is_some_and(|c| word(*c)) {
                end += 1;
            }
            return Some((at..end, end, true));
        }
        _ => return None,
    };
    let start = at + delimiter.len();
    if let Some(n) = text[start..].find(delimiter) {
        let end = start + n;
        return Some((start..end, end + delimiter.len(), true));
    }
    let end = if recover && delimiter.len() == 1 {
        fallback(text, start)
    } else {
        text.len()
    };
    Some((start..end, end, false))
}

fn value<const GRAMMAR: bool>(text: &str, at: usize) -> Option<(Value, Kind, Option<Range<usize>>)> {
    match text.as_bytes().get(at)? {
        b'#' | b'@' => {
            let key = number(text, at, false)?;
            let is_ref = text.as_bytes()[at] == b'@';
            let next = whitespace::<false>(text, key.end);
            if is_ref && text[next..].starts_with('=') && !text[next..].starts_with("==") {
                return None;
            }
            let range = at..key.end;
            Some((
                Value {
                    parts: Parts::Single(range.clone()),
                    range,
                },
                if is_ref { Kind::Reference } else { Kind::Tlk },
                is_ref.then_some(key),
            ))
        }
        b'(' => {
            let start = trivia::<GRAMMAR>(text, at + 1);
            if !text[start..].starts_with("AT") {
                return None;
            }
            let (_, end, closed) = piece(text, trivia::<GRAMMAR>(text, start + 2), true)?;
            let end = trivia::<GRAMMAR>(text, end);
            if !closed || text.as_bytes().get(end) != Some(&b')') {
                return None;
            }
            let range = at..end + 1;
            Some((
                Value {
                    parts: Parts::Single(range.clone()),
                    range,
                },
                Kind::At,
                None,
            ))
        }
        _ => {
            let (first, mut end, closed) = piece(text, at, true)?;
            if !closed {
                return None;
            }
            let mut parts = Parts::Single(first);
            loop {
                let next = trivia::<GRAMMAR>(text, end);
                if text.as_bytes().get(next) != Some(&b'^') {
                    break;
                }
                let Some((part, after, true)) = piece(text, trivia::<GRAMMAR>(text, next + 1), true) else {
                    break;
                };
                parts.push(part);
                end = after;
            }
            Some((Value { range: at..end, parts }, Kind::Text, None))
        }
    }
}

fn sound(text: &str, at: usize) -> Option<Range<usize>> {
    if text.as_bytes().get(at) != Some(&b'[') {
        return None;
    }
    let end = at + text[at..].find(']')? + 1;
    (end > at + 2 && !text[at..end].contains('\n')).then_some(at..end)
}

/// A source slice used by formatter content comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComparisonFragment {
    /// Code outside strings and comments.
    Code(Range<usize>),
    /// Literal content with delimiters removed.
    String(Range<usize>),
    /// Omitted comment, including its delimiters.
    Comment(Range<usize>),
}

/// Classify one complete source for the formatter's existing comparison policy.
#[must_use]
pub fn comparison(text: &str) -> Vec<ComparisonFragment> {
    let mut parts = Vec::new();
    let mut at = 0;
    let mut code_start = 0;
    while at < text.len() {
        let fragment = if text[at..].starts_with("/*") {
            let end = block(text, at, false).0;
            Some((end, Some(ComparisonFragment::Comment(at..end))))
        } else if text[at..].starts_with("//") {
            let end = at + text[at..].find('\n').unwrap_or(text.len() - at);
            Some((end, Some(ComparisonFragment::Comment(at..end))))
        } else if matches!(text.as_bytes()[at], b'~' | b'"' | b'%') {
            piece(text, at, false).map(|(range, end, _)| (end, Some(ComparisonFragment::String(range))))
        } else if text.as_bytes()[at] == b'[' {
            text[at + 1..].find(']').map(|offset| (at + offset + 2, None))
        } else {
            None
        };
        if let Some((end, fragment)) = fragment {
            if code_start < at {
                parts.push(ComparisonFragment::Code(code_start..at));
            }
            if let Some(fragment) = fragment {
                parts.push(fragment);
            }
            at = end;
            code_start = end;
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if code_start < text.len() {
        parts.push(ComparisonFragment::Code(code_start..text.len()));
    }
    parts
}

impl<'a> Document<'a> {
    /// Reads partial text without discarding readable entries or source trivia.
    #[must_use]
    pub fn read(text: &'a str) -> Self {
        Self::scan::<true>(text)
    }

    /// Read only index data, omitting female/sound projections that index consumers do not use.
    #[must_use]
    pub fn index(text: &'a str) -> Self {
        Self::scan::<false>(text)
    }

    fn scan<const DETAILS: bool>(text: &'a str) -> Self {
        let mut doc = Self {
            findings: DETAILS,
            text,
            entries: Vec::new(),
            unclosed_at: None,
            diagnostics: Vec::new(),
        };
        let mut i = 0;
        let mut covered = 0;
        while i < text.len() {
            if ws(text.as_bytes()[i]) || (DETAILS && matches!(text.as_bytes()[i], 11 | 12)) {
                i += 1;
            } else if text[i..].starts_with("//") {
                i += text[i..].find('\n').unwrap_or(text.len() - i);
            } else if text[i..].starts_with("/*") {
                let (end, closed) = block(text, i, true);
                if !closed {
                    doc.unclosed_at.get_or_insert(i);
                    doc.fault("unclosed-comment", i..end);
                }
                i = end;
            } else if text.as_bytes()[i] == b'@' {
                let key = if DETAILS {
                    number(text, trivia::<true>(text, i + 1) - 1, false)
                } else {
                    number(text, i, true)
                };
                let equals = key.as_ref().map(|k| trivia::<DETAILS>(text, k.end));
                let start = equals
                    .filter(|&p| text.as_bytes().get(p) == Some(&b'='))
                    .map(|p| trivia::<DETAILS>(text, p + 1));
                let read = start.and_then(|p| value::<DETAILS>(text, p));
                if let (Some(key), Some((value, kind, reference))) = (key, read) {
                    let mut end = value.range.end;
                    let mut female = None;
                    let mut sounds = Vec::new();
                    if DETAILS && kind == Kind::Text {
                        if let Some(s) = sound(text, trivia::<DETAILS>(text, end)) {
                            end = s.end;
                            sounds.push(s);
                        }
                        if let Some((v, Kind::Text, _)) = self::value::<DETAILS>(text, trivia::<DETAILS>(text, end)) {
                            end = v.range.end;
                            female = Some(v);
                            if let Some(s) = sound(text, trivia::<DETAILS>(text, end)) {
                                end = s.end;
                                sounds.push(s);
                            }
                        }
                    }
                    let next = value.range.end;
                    doc.entries.push(Entry {
                        key,
                        range: i..next,
                        value,
                        kind,
                        reference,
                        female,
                        sounds,
                        end,
                        resolved: doc.entries.len(),
                    });
                    covered = covered.max(end);
                    i = next;
                } else {
                    doc.fault("incomplete-entry", i..i + 1);
                    i += 1;
                }
            } else if text.as_bytes()[i] == b'[' {
                let close = text[i + 1..].find(']').map(|n| i + 1 + n);
                let newline = text[i + 1..].find('\n').map(|n| i + 1 + n);
                if let Some(end) = close.filter(|&end| newline.is_none_or(|line| end < line)) {
                    if i >= covered {
                        doc.fault("unexpected-sound", i..end + 1);
                    }
                    i = end + 1;
                } else {
                    if i >= covered {
                        doc.fault("unclosed-sound", i..i + 1);
                    }
                    i += 1;
                }
            } else if let Some((_, end, closed)) = piece(text, i, true) {
                if !closed {
                    doc.unclosed_at.get_or_insert(i);
                    doc.fault("unclosed-string", i..end);
                } else if i >= covered {
                    doc.fault("unexpected-text", i..end);
                }
                i = end;
            } else {
                let width = text[i..].chars().next().map_or(1, char::len_utf8);
                if i >= covered {
                    doc.fault("unexpected-token", i..i + width);
                }
                i += width;
            }
        }
        if !doc.entries.iter().any(|e| e.reference.is_some()) {
            return doc;
        }
        let by_key: HashMap<&str, usize> = doc
            .entries
            .iter()
            .enumerate()
            .map(|(n, e)| (&text[e.key.clone()], n))
            .collect();
        for index in 0..doc.entries.len() {
            let mut target = index;
            for _ in 0..16 {
                let Some(key) = &doc.entries[target].reference else {
                    break;
                };
                let Some(&next) = by_key.get(&text[key.clone()]) else {
                    break;
                };
                target = next;
            }
            if doc.entries[target].reference.is_none() {
                doc.entries[index].resolved = target;
            }
        }
        doc
    }

    fn fault(&mut self, code: &'static str, range: Range<usize>) {
        if self.findings {
            let message = match code {
                "unclosed-comment" => "Unterminated block comment",
                "unclosed-string" => "Unterminated string",
                "unclosed-sound" => "Unterminated sound reference",
                "unexpected-sound" => "Unexpected sound reference",
                "incomplete-entry" => "Expected an entry number, assignment and readable male value",
                _ => "Unexpected text outside a TRA entry",
            };
            self.diagnostics.push(Diagnostic { code, range, message });
        }
    }

    /// Original bytes, including every comment and malformed region.
    #[must_use]
    pub fn encode(&self) -> &[u8] {
        self.text.as_bytes()
    }

    /// Resolved male content under the index's lexical-key policy.
    #[must_use]
    pub fn source(&self, entry: &Entry) -> String {
        self.entries[entry.resolved]
            .value
            .parts
            .iter()
            .map(|r| &self.text[r.clone()])
            .collect()
    }
}

/// Maps internal byte offsets to UTF-16 offsets without allocating a point per ASCII byte.
#[derive(Debug, Clone)]
pub struct Coordinates {
    changes: Vec<(usize, usize)>,
    cursor: Cell<usize>,
    lines: Vec<usize>,
    line_cursor: Cell<usize>,
}

impl PartialEq for Coordinates {
    fn eq(&self, other: &Self) -> bool {
        self.changes == other.changes && self.lines == other.lines
    }
}
impl Eq for Coordinates {}

impl Coordinates {
    /// Source before BOM or newline normalization.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut changes = vec![(0, 0)];
        let mut at = 0;
        let mut deficit = 0;
        let bytes = text.as_bytes();
        // ASCII runs need no coordinate records. Scan them in blocks instead of decoding each character.
        while at < bytes.len() {
            let end = (at + 64).min(bytes.len());
            if bytes[at..end].is_ascii() {
                at = end;
                continue;
            }
            let skip = bytes[at..end].iter().position(|b| !b.is_ascii()).unwrap_or(end - at);
            at += skip;
            let Some(c) = text[at..].chars().next() else {
                break;
            };
            deficit += c.len_utf8() - c.len_utf16();
            at += c.len_utf8();
            changes.push((at, at - deficit));
        }
        let mut result = Self {
            changes,
            cursor: Cell::new(0),
            lines: vec![0],
            line_cursor: Cell::new(0),
        };
        for (at, _) in text.match_indices('\n') {
            let units = result.offset(at + 1);
            result.lines.push(units);
        }
        result.cursor.set(0);
        result
    }
    /// UTF-16 offset of a source boundary.
    #[must_use]
    pub fn offset(&self, byte: usize) -> usize {
        // Neighboring entry boundaries usually share one ASCII run between non-ASCII characters.
        let current = self.cursor.get();
        let index = if self.changes[current].0 <= byte && self.changes.get(current + 1).is_none_or(|&(at, _)| byte < at)
        {
            current
        } else {
            self.changes.partition_point(|&(at, _)| at <= byte).saturating_sub(1)
        };
        self.cursor.set(index);
        let (at, units) = self.changes[index];
        units + byte - at
    }

    /// LF-based line and UTF-16 column, matching the translation index's existing positions.
    #[must_use]
    pub fn position(&self, byte: usize) -> (usize, usize) {
        let units = self.offset(byte);
        let current = self.line_cursor.get();
        let line = if self.lines[current] <= units && self.lines.get(current + 1).is_none_or(|&at| units < at) {
            current
        } else {
            self.lines.partition_point(|&at| at <= units).saturating_sub(1)
        };
        self.line_cursor.set(line);
        (line, units - self.lines[line])
    }
}
