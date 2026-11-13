//! Compatibility policy for installer callers, using the shared string scanner.

use super::piece;

/// A refused strict installer reading; tolerant document reads remain available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Existing installer context and offset convention.
    Malformed {
        /// Detailed context using the caller's offset convention.
        message: String,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed { message } => f.write_str(message),
        }
    }
}
impl std::error::Error for Error {}

/// Male text with its lexical numeric key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Decimal key, conversion left to the calling runtime.
    pub key: String,
    /// Male text.
    pub text: String,
    /// Male content range in the supplied source.
    pub range: std::ops::Range<usize>,
}

fn space(c: char, native: bool) -> bool {
    if native {
        c.is_whitespace()
    } else {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
    }
}

fn skip_space(text: &str, mut at: usize, native: bool) -> usize {
    while let Some(c) = text[at..].chars().next().filter(|c| space(*c, native)) {
        at += c.len_utf8();
    }
    at
}

fn offset(text: &str, at: usize, native: bool) -> usize {
    if native {
        text[..at].chars().count()
    } else {
        text[..at].encode_utf16().count()
    }
}

fn skip(text: &str, mut at: usize, native: bool) -> Result<usize, String> {
    loop {
        at = skip_space(text, at, native);
        if text[at..].starts_with("//") {
            at += text[at..].find('\n').unwrap_or(text.len() - at);
        } else if text[at..].starts_with("/*") {
            let Some(end) = text[at + 2..].find("*/") else {
                return Err(format!("TRA: unterminated comment at {}", offset(text, at, native)));
            };
            at += end + 4;
        } else {
            return Ok(at);
        }
    }
}

fn string(text: &str, at: usize, native: bool) -> Result<Option<(String, usize)>, String> {
    if !matches!(text.as_bytes().get(at), Some(b'~' | b'"' | b'%')) {
        return Ok(None);
    }
    let Some((range, end, closed)) = piece(text, at, false) else {
        return Ok(None);
    };
    if !closed {
        let delim = if text[at..].starts_with("~~~~~") {
            "~~~~~"
        } else {
            &text[at..at + 1]
        };
        return Err(format!(
            "TRA: unterminated {delim} string at {}",
            offset(text, at, native)
        ));
    }
    Ok(Some((text[range].into(), end)))
}

fn sound(text: &str, at: usize, native: bool) -> Result<usize, String> {
    let at = skip(text, at, native)?;
    if text.as_bytes().get(at) != Some(&b'[') {
        return Ok(at);
    }
    let Some(end) = text[at..].find(']') else {
        return Err(if native {
            "TRA: unterminated sound".into()
        } else {
            format!("TRA: unterminated sound at {}", offset(text, at, false))
        });
    };
    Ok(at + end + 1)
}

/// Read the installer's existing strict subset. Native numeric bounds remain native.
///
/// # Errors
/// A malformed entry, with the existing caller's offset convention.
pub fn read(text: &str, native: bool) -> Result<Vec<Entry>, Error> {
    read_impl(text, native).map_err(|message| Error::Malformed { message })
}

fn read_impl(text: &str, native: bool) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut at = skip(text, 0, native)?;
    while at < text.len() {
        let failure = || format!("TRA: expected @<number> = at {}", offset(text, at, native));
        if text.as_bytes()[at] != b'@' {
            return Err(failure());
        }
        let Some(key) = super::number(text, at, false) else {
            return Err(failure());
        };
        if native && text[key.clone()].parse::<i64>().is_err() {
            return Err(failure());
        }
        let equals = skip_space(text, key.end, native);
        if text.as_bytes().get(equals) != Some(&b'=') {
            return Err(if native {
                format!("TRA: expected @<number> = at {}", offset(text, equals, true))
            } else {
                failure()
            });
        }
        let mut value_at = skip_space(text, equals + 1, native);
        // The JS prefix match sees only the first 32 UTF-16 units, including its trailing whitespace.
        if !native {
            let limit = text[at..]
                .char_indices()
                .find_map(|(i, _)| (text[at..at + i].encode_utf16().count() >= 32).then_some(at + i))
                .unwrap_or(text.len());
            if equals >= limit {
                return Err(failure());
            }
            value_at = value_at.min(limit);
        }
        let Some((value, end)) = string(text, value_at, native)? else {
            let key_text = if native {
                text[key.clone()].parse::<i64>().map_err(|_| failure())?.to_string()
            } else {
                text[key.clone()].into()
            };
            return Err(format!(
                "TRA: @{key_text} has no string at {}",
                offset(text, value_at, native)
            ));
        };
        let after_sound = sound(text, end, native)?;
        let female = skip(text, after_sound, native)?;
        let end = match string(text, female, native)? {
            Some((_, end)) => sound(text, end, native)?,
            None => female,
        };
        let range = piece(text, value_at, false).map_or(value_at..value_at, |(range, _, _)| range);
        out.push(Entry {
            key: text[key].into(),
            text: value,
            range,
        });
        at = skip(text, end, native)?;
    }
    Ok(out)
}
