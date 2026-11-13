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
