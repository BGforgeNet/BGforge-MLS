//! What an IDS signature says, and what an engine calls an object's fields (port of compilers/bcs signature.ts).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Bg,
    Iwd,
    Iwd2,
    Pst,
}

/// One parameter: `I:Value*Table` is type `I` tagged `Value` naming `Table`.
#[derive(Debug, Clone)]
pub struct Parameter {
    pub ty: u8,
    pub tag: String,
    pub table: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub name: String,
    pub parameters: Vec<Parameter>,
}

/// `^([^(]+)\((.*)\)$` over the trimmed text: a non-empty name before the first `(`, and a `)` last.
pub fn parse_signature(text: &str) -> Option<Signature> {
    let t = text.trim();
    let open = t.find('(')?;
    if open == 0 || !t.ends_with(')') || t.len() < open + 2 {
        return None;
    }
    let body = t[open + 1..t.len() - 1].trim();
    let parameters = if body.is_empty() {
        Vec::new()
    } else {
        body.split(',').map(parse_parameter).collect()
    };
    Some(Signature {
        name: t[..open].trim().to_string(),
        parameters,
    })
}

fn parse_parameter(text: &str) -> Parameter {
    let trimmed = text.trim();
    // The tag between `:` and `*` carries spaces ("Hit Points"), and the trailing `*` is not always written.
    let star = trimmed.find('*');
    let colon = trimmed.find(':');
    let tag_end = star.unwrap_or(trimmed.len());
    let table = star.map(|s| trimmed[s + 1..].trim()).unwrap_or("");
    let tag = match colon {
        // JS slice(start, end) with start > end is empty.
        Some(c) if c < tag_end => trimmed[c + 1..tag_end].trim().to_string(),
        _ => String::new(),
    };
    Parameter {
        ty: trimmed.as_bytes().first().copied().unwrap_or(0),
        tag,
        table: (!table.is_empty()).then(|| table.to_string()),
    }
}

/// The `Area` half of a packed pair; prefix, because `Area1`/`Area2` occur.
pub fn is_area_tag(tag: &str) -> bool {
    tag.to_lowercase().starts_with("area")
}

pub const ANYONE: &str = "ANYONE";
pub const IDENTIFIER_SLOTS: usize = 5;

pub fn object_targets(engine: Engine) -> &'static [&'static str] {
    match engine {
        Engine::Bg | Engine::Iwd => &["EA", "GENERAL", "RACE", "CLASS", "SPECIFIC", "GENDER", "ALIGN"],
        Engine::Pst => &[
            "EA", "FACTION", "TEAM", "GENERAL", "RACE", "CLASS", "SPECIFIC", "GENDER", "ALIGN",
        ],
        Engine::Iwd2 => &[
            "EA", "GENERAL", "RACE", "CLASS", "SPECIFIC", "GENDER", "ALIGNMNT", "SUBRACE", "AVCLASS", "CLASSMSK",
        ],
    }
}

pub fn trailing_fields(engine: Engine) -> usize {
    if engine == Engine::Iwd2 { 2 } else { 0 }
}

pub fn has_region(engine: Engine) -> bool {
    engine != Engine::Bg
}
