//! Reads a BCS into its tree, as `compilers/bcs/src/read.ts` does.
//!
//! A BCS line is a run of fields followed by the two-letter marker that opens or closes a block, with no
//! separator between them: `100AC` is a response weight of 100 followed by the marker that opens its first
//! action. Fields are matched as whole tokens (a number, a quoted string, a bracketed group); whatever no field
//! accounts for besides spaces is an error, so a construct this does not model is refused rather than misread.

use super::{BcsAction, BcsBlock, BcsObject, BcsResponse, BcsScript, BcsTrigger};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Sc,
    Cr,
    Co,
    Tr,
    Rs,
    Re,
    Ac,
    Ob,
}

impl Marker {
    fn parse(two: &[u8]) -> Option<Self> {
        Some(match two {
            b"SC" => Self::Sc,
            b"CR" => Self::Cr,
            b"CO" => Self::Co,
            b"TR" => Self::Tr,
            b"RS" => Self::Rs,
            b"RE" => Self::Re,
            b"AC" => Self::Ac,
            b"OB" => Self::Ob,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Sc => "SC",
            Self::Cr => "CR",
            Self::Co => "CO",
            Self::Tr => "TR",
            Self::Rs => "RS",
            Self::Re => "RE",
            Self::Ac => "AC",
            Self::Ob => "OB",
        }
    }
}

#[derive(Debug, Clone)]
enum Field {
    Int(f64),
    Str(Vec<u8>),
    Group(Vec<f64>),
}

#[derive(Debug)]
struct Token {
    marker: Marker,
    fields: Vec<Field>,
    line: usize,
}

impl Token {
    fn ints(&self) -> Vec<f64> {
        self.fields
            .iter()
            .filter_map(|f| match f {
                Field::Int(v) => Some(*v),
                Field::Str(_) | Field::Group(_) => None,
            })
            .collect()
    }

    fn strings(&self) -> Vec<Vec<u8>> {
        self.fields
            .iter()
            .filter_map(|f| match f {
                Field::Str(s) => Some(s.clone()),
                Field::Int(_) | Field::Group(_) => None,
            })
            .collect()
    }
}

/// JavaScript's `\s` over the one-byte range a script is read in: the ASCII controls 9 to 13, space, and the
/// no-break space 0xA0.
fn js_space(b: u8) -> bool {
    matches!(b, 9..=13 | b' ' | 0xa0)
}

fn preview(line: &[u8]) -> String {
    let shown: String = line.iter().take(60).map(|&b| char::from(b)).collect();
    format!("{shown:?}")
}

/// A JavaScript `Number` of an ASCII digit run with an optional sign, as the field pattern admits it.
fn number(digits: &[u8]) -> f64 {
    digits
        .iter()
        .skip(usize::from(digits.first() == Some(&b'-')))
        .fold(0.0, |n, &d| n * 10.0 + f64::from(d - b'0'))
        * if digits.first() == Some(&b'-') { -1.0 } else { 1.0 }
}

/// The fields of one line's content: `-?\d+`, `"[^"]*"` or `\[[^\]]*\]`, scanned left to right, skipping
/// anything else as the JavaScript global match does; the caller checks that only spaces were skipped.
fn fields(content: &[u8]) -> (Vec<Field>, usize, usize) {
    let mut out = Vec::new();
    let (mut consumed, mut spaces_in_fields) = (0, 0);
    let mut i = 0;
    while i < content.len() {
        let c = content[i];
        let start = i;
        if c == b'-' && content.get(i + 1).is_some_and(u8::is_ascii_digit) || c.is_ascii_digit() {
            i += 1;
            while i < content.len() && content[i].is_ascii_digit() {
                i += 1;
            }
            out.push(Field::Int(number(&content[start..i])));
        } else if c == b'"' {
            match content[i + 1..].iter().position(|&b| b == b'"') {
                Some(end) => {
                    out.push(Field::Str(content[i + 1..i + 1 + end].to_vec()));
                    i += end + 2;
                }
                None => {
                    i += 1;
                    continue;
                }
            }
        } else if c == b'[' {
            match content[i + 1..].iter().position(|&b| b == b']') {
                Some(end) => {
                    let inner = &content[i + 1..i + 1 + end];
                    let values = inner
                        .split(|&b| b == b'.' || b == b',')
                        .map(|part| {
                            let text = String::from_utf8_lossy(part);
                            // `Number` of an empty or non-numeric part, as the JavaScript reader computes it.
                            if text.trim().is_empty() {
                                0.0
                            } else {
                                text.trim().parse::<f64>().unwrap_or(f64::NAN)
                            }
                        })
                        .collect();
                    out.push(Field::Group(values));
                    i += end + 2;
                }
                None => {
                    i += 1;
                    continue;
                }
            }
        } else {
            i += 1;
            continue;
        }
        consumed += i - start;
        spaces_in_fields += content[start..i].iter().filter(|&&b| js_space(b)).count();
    }
    (out, consumed, spaces_in_fields)
}

fn tokenize(text: &[u8]) -> Result<Vec<Token>, String> {
    let mut lines: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
    if lines.last() == Some(&&b""[..]) {
        lines.pop();
    }
    let mut tokens = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        // WeiDU's REPLACE_BCS_BLOCK cuts a block without its line end, so removing one leaves an empty line in
        // the script; it holds no field and no marker.
        if line.is_empty() {
            continue;
        }
        let marker = (line.len() >= 2)
            .then(|| Marker::parse(&line[line.len() - 2..]))
            .flatten()
            .ok_or_else(|| format!("Not a BCS line (line {}): {}", index + 1, preview(line)))?;
        let content = &line[..line.len() - 2];
        let (fields, consumed, spaces_in_fields) = fields(content);
        // Everything the fields did not account for has to be the separators the writer puts back.
        if content.iter().filter(|&&b| !js_space(b)).count() != consumed - spaces_in_fields {
            return Err(format!("Unreadable BCS fields (line {}): {}", index + 1, preview(line)));
        }
        tokens.push(Token {
            marker,
            fields,
            line: index + 1,
        });
    }
    Ok(tokens)
}

struct Cursor {
    tokens: Vec<Token>,
    at: usize,
}

impl Cursor {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn peek_is(&self, marker: Marker) -> bool {
        self.peek().is_some_and(|t| t.marker == marker)
    }

    fn take(&mut self, expected: Marker) -> Result<&Token, String> {
        let token = self.tokens.get(self.at).ok_or_else(|| {
            format!(
                "Unclosed BCS block: expected {}, reached the end of the file",
                expected.name()
            )
        })?;
        if token.marker != expected {
            return Err(format!(
                "Expected {} but found {} (line {})",
                expected.name(),
                token.marker.name(),
                token.line
            ));
        }
        self.at += 1;
        Ok(token)
    }
}

/// An object's parts by position: numbers before the name are its fields and identifier chain, a bracketed
/// group its rectangle, numbers after the name (IWD2) its trailing fields.
fn object_from_fields(fields: &[Field]) -> Result<BcsObject, String> {
    let mut object = BcsObject {
        ints: Vec::new(),
        region: None,
        string: Vec::new(),
        trailing: None,
    };
    let mut named = false;
    let mut trailing = Vec::new();
    for field in fields {
        match field {
            Field::Group(values) => object.region = Some(rectangle(values)?),
            Field::Str(s) => {
                object.string.clone_from(s);
                named = true;
            }
            Field::Int(v) => {
                if named {
                    trailing.push(*v);
                } else {
                    object.ints.push(*v);
                }
            }
        }
    }
    if !trailing.is_empty() {
        object.trailing = Some(trailing);
    }
    Ok(object)
}

fn int32(v: f64) -> Result<i32, String> {
    if v.fract() == 0.0 && v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX) {
        Ok(v as i32)
    } else {
        Err(format!("a bracketed value {v} is not a 32-bit integer"))
    }
}

fn rectangle(values: &[f64]) -> Result<[i32; 4], String> {
    match values {
        [a, b, c, d] => Ok([int32(*a)?, int32(*b)?, int32(*c)?, int32(*d)?]),
        _ => Err(format!("an object rectangle has {} values, not 4", values.len())),
    }
}

fn read_object(cursor: &mut Cursor) -> Result<BcsObject, String> {
    cursor.take(Marker::Ob)?;
    let close = cursor.take(Marker::Ob)?;
    object_from_fields(&close.fields)
}

fn read_trigger(cursor: &mut Cursor) -> Result<BcsTrigger, String> {
    cursor.take(Marker::Tr)?;
    // A trigger's own fields sit on the line that opens its object, the object's on the one that closes it.
    if !cursor.peek_is(Marker::Ob) {
        return Err(format!(
            "Expected a trigger's fields at line {}",
            cursor.peek().map_or_else(|| "end".to_owned(), |t| t.line.to_string())
        ));
    }
    let head = cursor.take(Marker::Ob)?;
    let (ints, strings) = (head.ints(), head.strings());
    let point = head.fields.iter().find_map(|f| match f {
        Field::Group(values) => Some(values.clone()),
        Field::Int(_) | Field::Str(_) => None,
    });
    let close = cursor.take(Marker::Ob)?;
    let object = object_from_fields(&close.fields)?;
    cursor.take(Marker::Tr)?;
    let point = match point.as_deref() {
        None => None,
        Some([x, y]) => Some([int32(*x)?, int32(*y)?]),
        Some(other) => return Err(format!("a trigger point has {} values, not 2", other.len())),
    };
    Ok(BcsTrigger {
        ints,
        point,
        strings,
        object,
    })
}

fn read_action(cursor: &mut Cursor) -> Result<BcsAction, String> {
    cursor.take(Marker::Ac)?;
    if !cursor.peek_is(Marker::Ob) {
        return Err(format!(
            "Expected an action id at line {}",
            cursor.peek().map_or_else(|| "end".to_owned(), |t| t.line.to_string())
        ));
    }
    let id = cursor.take(Marker::Ob)?.ints().first().copied().unwrap_or(0.0);
    let first = cursor.take(Marker::Ob)?;
    let mut objects = vec![object_from_fields(&first.fields)?];
    while cursor.peek_is(Marker::Ob) {
        objects.push(read_object(cursor)?);
    }
    let tail = cursor.take(Marker::Ac)?;
    Ok(BcsAction {
        id,
        objects,
        ints: tail.ints(),
        strings: tail.strings(),
    })
}

fn read_response(cursor: &mut Cursor) -> Result<BcsResponse, String> {
    cursor.take(Marker::Re)?;
    // The weight rides on whatever marker comes next: the first action's opener, or the response's own closer.
    let weight = cursor.peek().and_then(|t| t.ints().first().copied()).unwrap_or(0.0);
    let mut actions = Vec::new();
    while cursor.peek_is(Marker::Ac) {
        actions.push(read_action(cursor)?);
    }
    cursor.take(Marker::Re)?;
    Ok(BcsResponse { weight, actions })
}

fn read_block(cursor: &mut Cursor) -> Result<BcsBlock, String> {
    cursor.take(Marker::Cr)?;
    cursor.take(Marker::Co)?;
    let mut triggers = Vec::new();
    while cursor.peek_is(Marker::Tr) {
        triggers.push(read_trigger(cursor)?);
    }
    cursor.take(Marker::Co)?;
    cursor.take(Marker::Rs)?;
    let mut responses = Vec::new();
    while cursor.peek_is(Marker::Re) {
        responses.push(read_response(cursor)?);
    }
    cursor.take(Marker::Rs)?;
    cursor.take(Marker::Cr)?;
    Ok(BcsBlock { triggers, responses })
}

/// Reads a BCS.
///
/// # Errors
/// An empty file, a line that is not a BCS line, a field the reader cannot account for, or a block out of order,
/// with the TypeScript reader's message.
pub fn read(text: &[u8]) -> Result<BcsScript, String> {
    // A file with no bytes is not a script with no blocks: that one is still `SC`/`SC`.
    if text.is_empty() {
        return Err("Empty file: a BCS holds at least the SC markers".to_owned());
    }
    let mut cursor = Cursor {
        tokens: tokenize(text)?,
        at: 0,
    };
    cursor.take(Marker::Sc)?;
    let mut blocks = Vec::new();
    while cursor.peek_is(Marker::Cr) {
        blocks.push(read_block(&mut cursor)?);
    }
    cursor.take(Marker::Sc)?;
    if cursor.at < cursor.tokens.len() {
        return Err("Trailing content after the closing SC".to_owned());
    }
    Ok(BcsScript { blocks })
}
