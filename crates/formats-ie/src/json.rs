//! Compact JSON for reports, written by hand so the library carries no serialization dependency.

/// Appends `bytes` as a JSON string: printable ASCII as itself, every other byte as the code point of the same value,
/// so a resource reference holding a control byte survives the report readably.
pub(crate) fn push_bytes_as_string(out: &mut String, bytes: &[u8]) {
    out.push('"');
    for &byte in bytes {
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\u{byte:04x}")),
        }
    }
    out.push('"');
}

/// Appends `text` as a JSON string.
pub(crate) fn push_str(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::{push_bytes_as_string, push_str};

    #[test]
    fn bytes_outside_printable_ascii_are_escaped_by_value() {
        let mut out = String::new();
        push_bytes_as_string(&mut out, b"A\x01\"\\\xe9");
        // Spelled out by character: the byte 0xe9 becomes the six ASCII characters of its escape.
        let escaped_e9: String = ['\\', 'u', '0', '0', 'e', '9'].iter().collect();
        assert_eq!(out, format!(r#""A\u0001\"\\{escaped_e9}""#));
    }

    #[test]
    fn text_escapes_quotes_backslashes_and_control_characters() {
        let mut out = String::new();
        push_str(&mut out, "a\"b\\c\nd");
        assert_eq!(out, r#""a\"b\\c\u000ad""#);
    }
}
