//! WeiDU's text semantics for the host, ported from `mods/lib/weidu-regex.ts` and `mods/lib/weidu-text.ts`: OCaml
//! `Str` expressions over the `regex` crate, `REPLACE_EVALUATE`, `Str` templates, `READ_2DA_ENTRIES_NOW` and TRA.
//! Text is one character per byte of the file, as the TypeScript side reads it.

use regex::{Captures, Regex};

/// One `Str` pattern compiled twice: anchored at the start of the text given, for `Str.string_match`, and
/// free, for `Str.search_forward`.
#[derive(Debug)]
pub struct StrRegex {
    at: Regex,
    search: Regex,
}

const SPECIAL: &[char] = &['$', '^', '\\', '.', '*', '+', '?', '[', ']'];

fn other_case(c: char) -> Option<char> {
    if c.is_ascii_uppercase() {
        Some(c.to_ascii_lowercase())
    } else if c.is_ascii_lowercase() {
        Some(c.to_ascii_uppercase())
    } else {
        None
    }
}

fn code(c: char) -> String {
    format!("\\x{{{:x}}}", u32::from(c))
}

fn literal(c: char, fold: bool, pattern: &str) -> Result<String, String> {
    if u32::from(c) > 0xff {
        return Err(format!(
            "regexp {pattern:?}: a WeiDU regexp holds one-byte characters, got {c:?}"
        ));
    }
    Ok(match other_case(c).filter(|_| fold) {
        Some(o) => format!("[{}{}]", code(c), code(o)),
        None => code(c),
    })
}

/// A `[...]` set starting at `start`; the class source and the index past its `]`.
fn char_set(chars: &[char], start: usize, fold: bool, pattern: &str) -> Result<(String, usize), String> {
    let mut i = start + 1;
    let complement = chars.get(i) == Some(&'^');
    if complement {
        i += 1;
    }
    let mut members: Vec<char> = Vec::new();
    let mut first = true;
    while i < chars.len() && (first || chars[i] != ']') {
        first = false;
        let from = chars[i];
        if chars.get(i + 1) == Some(&'-') && i + 2 < chars.len() && chars[i + 2] != ']' {
            let to = chars[i + 2];
            if to < from {
                return Err(format!("regexp {pattern:?}: set range {from}-{to} is reversed"));
            }
            members.extend(from..=to);
            i += 3;
        } else {
            members.push(from);
            i += 1;
        }
    }
    if i >= chars.len() {
        return Err(format!("regexp {pattern:?}: unterminated [ at {start}"));
    }
    if fold {
        let extra: Vec<char> = members.iter().filter_map(|&c| other_case(c)).collect();
        members.extend(extra);
    }
    let body: String = members.iter().map(|&c| code(c)).collect();
    // An empty plain set matches nothing, an empty complemented one anything; the crate takes neither as `[]`.
    let class = match (body.is_empty(), complement) {
        (true, false) => "[^\\x{0}-\\x{10ffff}]".to_owned(),
        (true, true) => "[\\x{0}-\\x{10ffff}]".to_owned(),
        (false, true) => format!("[^{body}]"),
        (false, false) => format!("[{body}]"),
    };
    Ok((class, i + 1))
}

/// `Str` syntax as the `regex` crate's: groups keep their numbers.
fn translate(pattern: &str, fold: bool) -> Result<String, String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut atom = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let Some(&next) = chars.get(i + 1) else {
                return Err(format!("regexp {pattern:?} ends in a backslash"));
            };
            i += 2;
            match next {
                '(' => {
                    out.push('(');
                    atom = false;
                }
                ')' => {
                    out.push(')');
                    atom = true;
                }
                '|' => {
                    out.push('|');
                    atom = false;
                }
                'b' => {
                    out.push_str("\\b");
                    atom = false;
                }
                s if SPECIAL.contains(&s) => {
                    out.push_str(&literal(s, fold, pattern)?);
                    atom = true;
                }
                other => return Err(format!("regexp {pattern:?}: \\{other} is not supported")),
            }
            continue;
        }
        match c {
            '*' | '+' | '?' if atom => {
                out.push(c);
                atom = false;
            }
            '.' => {
                out.push_str("[^\\n]");
                atom = true;
            }
            '^' => {
                out.push_str("(?m:^)");
                atom = false;
            }
            '$' => {
                out.push_str("(?m:$)");
                atom = false;
            }
            '[' => {
                let (class, end) = char_set(&chars, i, fold, pattern)?;
                out.push_str(&class);
                atom = true;
                i = end;
                continue;
            }
            other => {
                out.push_str(&literal(other, fold, pattern)?);
                atom = true;
            }
        }
        i += 1;
    }
    Ok(out)
}

impl StrRegex {
    /// Compiles a `Str` pattern; `fold` is `Str.regexp_case_fold`.
    ///
    /// # Errors
    /// Syntax the port does not model, or what the crate refuses.
    pub fn new(pattern: &str, fold: bool) -> Result<Self, String> {
        let source = translate(pattern, fold)?;
        let compiled = |s: &str| Regex::new(s).map_err(|e| format!("regexp {pattern:?}: {e}"));
        Ok(Self {
            at: compiled(&format!("\\A(?:{source})"))?,
            search: compiled(&source)?,
        })
    }

    /// `STRING_MATCHES_REGEXP`: a match from position 0, with no end anchor.
    #[must_use]
    pub fn matches_prefix(&self, text: &str) -> bool {
        self.at.is_match(text)
    }

    fn search<'t>(&self, text: &'t str, from: usize) -> Option<Captures<'t>> {
        self.search.captures_at(text, from)
    }
}

/// The groups of a match by index, `None` for a group that took no part.
#[must_use]
pub fn groups(caps: &Captures<'_>) -> Vec<Option<String>> {
    (0..caps.len())
        .map(|i| caps.get(i).map(|m| m.as_str().to_owned()))
        .collect()
}

/// `Str`'s replacement template: `\0` to `\9` insert a group, `\\` a backslash.
///
/// # Errors
/// A group that did not match, or an escape `Str` templates do not have.
pub fn expand_template(template: &str, groups: &[Option<String>]) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some(d @ '0'..='9') => {
                let n = usize::from(u8::try_from(d).unwrap_or(b'0') - b'0');
                match groups.get(n) {
                    Some(Some(g)) => out.push_str(g),
                    _ => return Err(format!("replacement {template:?}: group {d} did not match")),
                }
            }
            other => {
                return Err(format!(
                    "replacement {template:?}: \\{} is not a Str template escape",
                    other.map(String::from).unwrap_or_default()
                ));
            }
        }
    }
    Ok(out)
}

/// `Str.global_replace`: every non-overlapping match, left to right, replaced by the expanded template.
///
/// # Errors
/// A template the match cannot fill.
pub fn global_replace(text: &str, re: &StrRegex, template: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut from = 0;
    let mut at = 0;
    while at <= text.len() {
        let Some(caps) = re.search(text, at) else { break };
        let Some(whole) = caps.get(0) else { break };
        out.push_str(&text[from..whole.start()]);
        out.push_str(&expand_template(template, &groups(&caps))?);
        from = whole.end();
        // An empty match advances by one character, copying it, as `Str.global_substitute` does.
        if whole.end() == whole.start() {
            match text[whole.end()..].chars().next() {
                Some(c) => {
                    out.push(c);
                    from = whole.end() + c.len_utf8();
                }
                None => break,
            }
        }
        at = from;
    }
    out.push_str(&text[from.min(text.len())..]);
    Ok(out)
}

/// `REPLACE_EVALUATE`: from each match onward, the template `replacement(groups)` returns replaces the first match
/// of the rest of the text, and the search resumes the template's length past where the match started.
///
/// # Errors
/// What `replacement` returns as an error, or a template the match cannot fill.
pub fn replace_evaluate(
    text: &str,
    re: &StrRegex,
    mut replacement: impl FnMut(Vec<Option<String>>) -> Result<String, String>,
) -> Result<(String, usize), String> {
    let mut work = text.to_owned();
    let mut replaced = 0;
    let mut i = 0;
    while i <= work.len() {
        let Some(start) = re.search(&work, i).and_then(|c| c.get(0)).map(|m| m.start()) else {
            break;
        };
        let template = replacement(groups(&re.search(&work, i).ok_or("the match vanished")?))?;
        let after = work[start..].to_owned();
        // `Str.replace_first` over the rest: its own first match, the rest starting a line for `^`.
        let caps = re
            .search(&after, 0)
            .ok_or("REPLACE_EVALUATE: the pattern matched once and not again")?;
        let first = caps.get(0).ok_or("REPLACE_EVALUATE: a match without its text")?;
        let expanded = expand_template(&template, &groups(&caps))?;
        let rebuilt = format!(
            "{}{}{}{}",
            &work[..start],
            &after[..first.start()],
            expanded,
            &after[first.end()..]
        );
        work = rebuilt;
        replaced += 1;
        i = start + template.len();
    }
    Ok((work, replaced))
}

/// `READ_2DA_ENTRIES_NOW`: lines split on runs of CR and LF, each on runs of spaces and tabs, and every line with
/// at least `min_columns` tokens kept, in order.
#[must_use]
pub fn read_2da(text: &str, min_columns: usize) -> Vec<Vec<String>> {
    text.split(['\r', '\n'])
        .map(|line| {
            line.split([' ', '\t'])
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|tokens| tokens.len() >= min_columns)
        .collect()
}

/// A TRA file: `@<n> = <string> [<sound>] [<female string> [<sound>]]`, strings delimited by `~`, `"`, `%` or
/// `~~~~~`, with `//` and `/* */` comments between entries; the female variant and sounds are read past.
///
/// # Errors
/// A malformed entry, with its offset.
pub fn read_tra(text: &str) -> Result<Vec<(i64, String)>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<(i64, String)> = Vec::new();
    let mut i = 0;
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| chars.get(i + k) == Some(&c));
    let skip = |i: &mut usize| -> Result<(), String> {
        loop {
            while *i < chars.len() && chars[*i].is_whitespace() {
                *i += 1;
            }
            if starts(*i, "//") {
                while *i < chars.len() && chars[*i] != '\n' {
                    *i += 1;
                }
            } else if starts(*i, "/*") {
                let mut j = *i + 2;
                while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                    j += 1;
                }
                if j + 1 >= chars.len() {
                    return Err(format!("TRA: unterminated comment at {i}"));
                }
                *i = j + 2;
            } else {
                return Ok(());
            }
        }
    };
    let string = |i: &mut usize| -> Result<Option<String>, String> {
        for (open, close) in [("~~~~~", "~~~~~"), ("~", "~"), ("\"", "\""), ("%", "%")] {
            if !starts(*i, open) {
                continue;
            }
            let body = *i + open.chars().count();
            let mut j = body;
            while j < chars.len() && !starts(j, close) {
                j += 1;
            }
            if j >= chars.len() {
                return Err(format!("TRA: unterminated {open} string at {i}"));
            }
            let value: String = chars[body..j].iter().collect();
            *i = j + close.chars().count();
            return Ok(Some(value));
        }
        Ok(None)
    };
    let sound = |i: &mut usize| -> Result<(), String> {
        skip(i)?;
        if chars.get(*i) != Some(&'[') {
            return Ok(());
        }
        while *i < chars.len() && chars[*i] != ']' {
            *i += 1;
        }
        if *i >= chars.len() {
            return Err("TRA: unterminated sound".to_owned());
        }
        *i += 1;
        Ok(())
    };
    skip(&mut i)?;
    while i < chars.len() {
        if chars[i] != '@' {
            return Err(format!("TRA: expected @<number> = at {i}"));
        }
        let mut j = i + 1;
        if chars.get(j) == Some(&'-') {
            j += 1;
        }
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        let number: String = chars[i + 1..j].iter().collect();
        let n: i64 = number
            .parse()
            .map_err(|_| format!("TRA: expected @<number> = at {i}"))?;
        i = j;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if chars.get(i) != Some(&'=') {
            return Err(format!("TRA: expected @<number> = at {i}"));
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let Some(value) = string(&mut i)? else {
            return Err(format!("TRA: @{n} has no string at {i}"));
        };
        sound(&mut i)?;
        skip(&mut i)?;
        if string(&mut i)?.is_some() {
            sound(&mut i)?;
        }
        match out.iter_mut().find(|(k, _)| *k == n) {
            Some(entry) => entry.1 = value,
            None => out.push((n, value)),
        }
        skip(&mut i)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn re(p: &str, fold: bool) -> Result<StrRegex, String> {
        StrRegex::new(p, fold)
    }

    #[test]
    fn str_matches_as_weidu_does() -> Result<(), String> {
        assert!(re("ring05", true)?.matches_prefix("RING05A"));
        assert!(!re("ring05", true)?.matches_prefix("ARING05"));
        assert!(!re("^\\(ring05\\)$", true)?.matches_prefix("ring05a"));
        assert!(re("x.y", false)?.matches_prefix("x\ry"));
        assert!(!re("x.y", false)?.matches_prefix("x\ny"));
        assert!(re("(a|b)", false)?.matches_prefix("(a|b)"));
        assert_eq!(global_replace("ab\nab", &re("^a", false)?, "X")?, "Xb\nXb");
        assert_eq!(global_replace("Ab", &re("[a]", true)?, "x")?, "xb");
        assert_eq!(
            global_replace("ab", &re("\\(a\\)\\(b\\)", false)?, "\\2\\1\\\\")?,
            "ba\\"
        );
        assert!(re("\\{a", false).is_err());
        Ok(())
    }

    #[test]
    fn replace_evaluate_resumes_past_the_template() -> Result<(), String> {
        let pattern = re("GiveItemCreate(\"\\(ring07\\)\"\\(.*\\))", true)?;
        let (out, n) = replace_evaluate(
            "GiveItemCreate(\"ring07\",P) GiveItemCreate(\"ring07\",Q)",
            &pattern,
            |g| {
                Ok(format!(
                    "GiveItemCreate(\"amul10\"{})",
                    g[2].clone().unwrap_or_default()
                ))
            },
        )?;
        assert_eq!(
            (out.as_str(), n),
            ("GiveItemCreate(\"amul10\",P) GiveItemCreate(\"ring07\",Q)", 1)
        );
        Ok(())
    }

    #[test]
    fn tables_and_tra_read_as_weidu_reads_them() -> Result<(), String> {
        let rows = read_2da("//order\n\tarow02  none\r\narow11 arow02\n", 2);
        assert_eq!(rows, vec![vec!["arow02", "none"], vec!["arow11", "arow02"]]);
        let tra = read_tra("// h\n@1 = ~one~ [S]\n@2 = \"two\"\n/* c */ @3 = %three% ~f~\n@104 = ~~~~~a ~t~ b~~~~~")?;
        assert_eq!(
            tra,
            vec![
                (1, "one".to_owned()),
                (2, "two".to_owned()),
                (3, "three".to_owned()),
                (104, "a ~t~ b".to_owned())
            ]
        );
        Ok(())
    }
}
