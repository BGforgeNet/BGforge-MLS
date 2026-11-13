//! Text resource decoding and source coordinates shared by IDS and 2DA.

use std::ops::Range;
use std::sync::OnceLock;

/// The caller's encoding, never guessed from the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Installed tables and WHATWG Latin-1.
    Windows1252,
    /// Editor text and explicitly decoded installer strings.
    Utf8,
}

/// Zero-based LSP position, measured in UTF-16 code units.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// Logical line.
    pub line: usize,
    /// UTF-16 column.
    pub character: usize,
}

/// Exclusive-ended range in the decoded source and original bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// First character.
    pub start: Position,
    /// Position after the last character.
    pub end: Position,
    /// First original byte, including any encryption prefix.
    pub byte_start: usize,
    /// Position after the last original byte.
    pub byte_end: usize,
}

/// A recoverable text finding. Reading always retains the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable machine-readable finding name.
    pub code: &'static str,
    /// Explanation of the fault.
    pub message: String,
    /// Source range of the fault.
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Point {
    text_offset: usize,
    byte_offset: usize,
    position: Position,
}

/// Decoded text plus an unchanged copy of the source and its coordinate map.
#[derive(Debug, Clone, Eq)]
pub struct Source {
    /// Text before trimming, newline normalization or BOM handling.
    pub text: String,
    /// Whether XOR was applied.
    pub encrypted: bool,
    /// Non-ASCII bytes after decryption, for the archive's encoding warning.
    pub non_ascii: usize,
    /// Invalid UTF-8 was retained in the original and replaced in the decoded view.
    pub invalid_encoding: bool,
    original: Vec<u8>,
    points: Vec<Point>,
    ascii_points: OnceLock<Vec<Point>>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
            && self.encrypted == other.encrypted
            && self.non_ascii == other.non_ascii
            && self.invalid_encoding == other.invalid_encoding
            && self.original == other.original
    }
}

const XOR_KEY: [u8; 64] = [
    0x88, 0xa8, 0x8f, 0xba, 0x8a, 0xd3, 0xb9, 0xf5, 0xed, 0xb1, 0xcf, 0xea, 0xaa, 0xe4, 0xb5, 0xfb, 0xeb, 0x82, 0xf9,
    0x90, 0xca, 0xc9, 0xb5, 0xe7, 0xdc, 0x8e, 0xb7, 0xac, 0xee, 0xf7, 0xe0, 0xca, 0x8e, 0xea, 0xca, 0x80, 0xce, 0xc5,
    0xad, 0xb7, 0xc4, 0xd0, 0x84, 0x93, 0xd5, 0xf0, 0xeb, 0xc8, 0xb4, 0x9d, 0xcc, 0xaf, 0xa5, 0x95, 0xba, 0x99, 0x87,
    0xd2, 0x9d, 0xe3, 0x91, 0xba, 0x90, 0xca,
];

impl Source {
    /// Decodes every byte. Bad UTF-8 becomes a finding, never a read refusal.
    #[must_use]
    pub fn decode(bytes: &[u8], encoding: Encoding, xor: bool) -> Self {
        let encrypted = xor && bytes.starts_with(&[0xff, 0xff]);
        let prefix = if encrypted { 2 } else { 0 };
        let plain: Vec<u8> = if encrypted {
            bytes[prefix..]
                .iter()
                .enumerate()
                .map(|(i, b)| b ^ XOR_KEY[i % XOR_KEY.len()])
                .collect()
        } else {
            bytes.to_vec()
        };
        let ascii = plain.is_ascii();
        let mut source = Self {
            text: if ascii {
                String::new()
            } else {
                String::with_capacity(plain.len())
            },
            encrypted,
            non_ascii: if ascii {
                0
            } else {
                plain.iter().filter(|b| !b.is_ascii()).count()
            },
            invalid_encoding: false,
            original: bytes.to_vec(),
            points: Vec::new(),
            ascii_points: OnceLock::new(),
        };
        if ascii {
            // ASCII has identical byte and UTF-16 offsets between line breaks.
            source.text = match String::from_utf8(plain) {
                Ok(text) => text,
                Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
            };
            return source;
        }
        let mut at = 0;
        let mut position = Position::default();
        let mut previous_cr = false;
        while at < plain.len() {
            let (c, width) = match encoding {
                Encoding::Windows1252 => (windows_1252(plain[at]), 1),
                Encoding::Utf8 => match std::str::from_utf8(&plain[at..]) {
                    Ok(text) => {
                        for c in text.chars() {
                            source.push(c, at + prefix, c.len_utf8(), &mut position, &mut previous_cr);
                            at += c.len_utf8();
                        }
                        break;
                    }
                    Err(error) if error.valid_up_to() > 0 => {
                        // The validator established this prefix as UTF-8.
                        let valid = std::str::from_utf8(&plain[at..at + error.valid_up_to()]).unwrap_or("");
                        for c in valid.chars() {
                            source.push(c, at + prefix, c.len_utf8(), &mut position, &mut previous_cr);
                            at += c.len_utf8();
                        }
                        continue;
                    }
                    Err(error) => {
                        source.invalid_encoding = true;
                        ('\u{fffd}', error.error_len().unwrap_or(plain.len() - at))
                    }
                },
            };
            source.push(c, at + prefix, width, &mut position, &mut previous_cr);
            at += width;
        }
        source.points.push(Point {
            text_offset: source.text.len(),
            byte_offset: bytes.len(),
            position,
        });
        source
    }

    fn push(
        &mut self,
        c: char,
        byte_offset: usize,
        byte_width: usize,
        position: &mut Position,
        previous_cr: &mut bool,
    ) {
        // ASCII runs advance byte, UTF-8 and UTF-16 offsets equally. Only their boundaries need records.
        let boundary = !c.is_ascii() || matches!(c, '\r' | '\n');
        if boundary || self.points.is_empty() {
            self.points.push(Point {
                text_offset: self.text.len(),
                byte_offset,
                position: *position,
            });
        }
        self.text.push(c);
        if c == '\r' || (c == '\n' && !*previous_cr) {
            position.line += 1;
            position.character = 0;
        } else if c != '\n' {
            position.character += c.len_utf16();
        }
        *previous_cr = c == '\r';
        if boundary {
            self.points.push(Point {
                text_offset: self.text.len(),
                byte_offset: byte_offset + byte_width,
                position: *position,
            });
        }
    }

    /// Exact input, including encryption and invalid bytes.
    #[must_use]
    pub fn original(&self) -> &[u8] {
        &self.original
    }

    /// Maps a decoded UTF-8 byte range to source positions. Ranges are clamped to the source.
    #[must_use]
    pub fn span(&self, range: Range<usize>) -> Span {
        // Healthy ASCII lookups need no source map. Build it once only when a finding or span requests it.
        let points = if self.points.is_empty() {
            self.ascii_points.get_or_init(|| {
                let prefix = self.original.len() - self.text.len();
                let mut points = vec![Point {
                    text_offset: 0,
                    byte_offset: prefix,
                    position: Position::default(),
                }];
                let mut line = 0;
                for (offset, c) in self.text.bytes().enumerate() {
                    if matches!(c, b'\r' | b'\n') {
                        if c == b'\r' || offset == 0 || self.text.as_bytes()[offset - 1] != b'\r' {
                            line += 1;
                        }
                        points.push(Point {
                            text_offset: offset + 1,
                            byte_offset: offset + 1 + prefix,
                            position: Position { line, character: 0 },
                        });
                    }
                }
                points
            })
        } else {
            &self.points
        };
        let point = |offset: usize| {
            let offset = offset.min(self.text.len());
            let index = points.partition_point(|p| p.text_offset <= offset).saturating_sub(1);
            let base = &points[index];
            let delta = offset - base.text_offset;
            (
                Position {
                    line: base.position.line,
                    character: base.position.character + delta,
                },
                base.byte_offset + delta,
            )
        };
        let start = point(range.start);
        let end = point(range.end);
        Span {
            start: start.0,
            end: end.0,
            byte_start: start.1,
            byte_end: end.1,
        }
    }

    /// Findings from byte decoding alone.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        if self.invalid_encoding {
            vec![Diagnostic {
                code: "invalid-encoding",
                message: "Invalid UTF-8 bytes retained in the source".to_owned(),
                span: self.span(0..self.text.len()),
            }]
        } else {
            Vec::new()
        }
    }
}

/// JavaScript whitespace, including BOM but excluding NEXT LINE.
#[must_use]
pub fn whitespace(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}',
        '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}',
        '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}',
        '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        other => char::from(other),
    }
}
