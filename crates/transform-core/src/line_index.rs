use crate::{Position, SourceSpan};

/// One immutable source index. Sparse UTF-16 corrections also bound lookups on a long Unicode line.
#[derive(Debug)]
pub struct LineIndex<'a> {
    text: &'a str,
    starts: Vec<usize>,
    corrections: Vec<(usize, usize)>,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        let mut corrections = vec![(0, 0)];
        let mut extra = 0;
        let mut chars = text.char_indices().peekable();
        while let Some((offset, ch)) = chars.next() {
            let mut end = offset + ch.len_utf8();
            if ch.len_utf8() != ch.len_utf16() {
                extra += ch.len_utf8() - ch.len_utf16();
                corrections.push((end, extra));
            }
            if ch == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
                chars.next();
                end += 1;
            }
            if matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                starts.push(end);
            }
        }
        Self {
            text,
            starts,
            corrections,
        }
    }

    pub fn position(&self, offset: u32) -> Position {
        let byte = self.text.floor_char_boundary((offset as usize).min(self.text.len()));
        // A prefix ending between CR and LF has already consumed the break, just like the full CRLF.
        let end =
            if byte > 0 && self.text.as_bytes().get(byte) == Some(&b'\n') && self.text.as_bytes()[byte - 1] == b'\r' {
                byte + 1
            } else {
                byte
            };
        let line = self.starts.partition_point(|start| *start <= end) - 1;
        let start = self.starts[line];
        let correction = |offset| self.corrections[self.corrections.partition_point(|(byte, _)| *byte <= offset) - 1].1;
        Position {
            byte: byte as u32,
            line: line as u32,
            column: (end - start - (correction(end) - correction(start))) as u32,
        }
    }

    pub fn span(&self, start: u32, end: u32) -> SourceSpan {
        SourceSpan {
            start: self.position(start),
            end: self.position(end),
        }
    }

    /// Absolute UTF-16 offset for source edit anchors, using the same sparse corrections as positions.
    pub fn utf16_offset(&self, offset: u32) -> u32 {
        let byte = self.text.floor_char_boundary((offset as usize).min(self.text.len()));
        let correction = self.corrections[self.corrections.partition_point(|(end, _)| *end <= byte) - 1].1;
        (byte - correction) as u32
    }
}
