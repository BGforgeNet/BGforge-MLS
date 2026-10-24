//! WeiDU's game predicates (`GAME_IS`, `ENGINE_IS`, `GAME_INCLUDES`), each marker file tested through the caller's
//! `exists`, which may run script code and so fail with the caller's own error type.

/// The game predicates of `mods/lib/weidu-game.ts`.
#[derive(Debug, Clone, Copy)]
pub enum Predicate {
    GameIs,
    EngineIs,
    GameIncludes,
}

struct Markers {
    tutu: bool,
    bgt: bool,
    ca: bool,
    iwdinbg2: bool,
    eet: bool,
    bg2: bool,
    tob: bool,
    iwd2: bool,
    pst: bool,
    bg1: bool,
    tosc: bool,
    iwd1: bool,
    how: bool,
    tolm: bool,
    ttsc: bool,
    bgee: bool,
    bg2ee: bool,
    iwdee: bool,
    pstee: bool,
}

fn markers<E>(exists: &mut dyn FnMut(&str) -> Result<bool, E>, game_check: bool) -> Result<Markers, E> {
    let mut conversion = |file: &str| -> Result<bool, E> { if game_check { exists(file) } else { Ok(false) } };
    let (tutu, bgt, ca, iwdinbg2, eet) = (
        conversion("fw0125.are")?,
        conversion("ar7200.are")?,
        conversion("tc1300.are")?,
        conversion("ar9201.are")?,
        conversion("eet.flag")?,
    );
    Ok(Markers {
        tutu,
        bgt,
        ca,
        iwdinbg2,
        eet,
        bg2: exists("ar0083.are")?,
        tob: exists("ar6111.are")?,
        iwd2: exists("ar6050.are")?,
        pst: exists("ar0104a.are")?,
        bg1: exists("ar0125.are")?,
        tosc: exists("ar2003.are")?,
        iwd1: exists("ar2116.are")?,
        how: exists("ar9109.are")?,
        tolm: exists("ar9715.are")?,
        ttsc: exists("fw2003.are")?,
        bgee: exists("oh1000.are")?,
        bg2ee: exists("oh6000.are")?,
        iwdee: exists("howparty.2da")?,
        pstee: exists("pstchar.2da")?,
    })
}

fn is(name: &str, m: &Markers) -> Result<bool, String> {
    Ok(match name.to_ascii_uppercase().as_str() {
        "BG2" | "SOA" => m.bg2 && !m.tutu && !m.tob && !m.ca && !m.iwdinbg2,
        "TOB" => m.bg2 && !m.tutu && m.tob && !m.ca && !m.iwdinbg2 && !m.bg2ee,
        "IWD2" => m.iwd2,
        "PST" => m.pst && !m.pstee,
        "BG1" => m.bg1 && !m.tosc && !m.bg2,
        "TOTSC" => m.bg1 && m.tosc && !m.bg2 && !m.iwd1 && !m.bgee,
        "IWD" | "IWD1" => m.iwd1 && !m.how && !m.tolm && !m.bg2,
        "HOW" => m.iwd1 && m.how && !m.tolm && !m.bg2,
        "TOTLM" => m.iwd1 && m.how && m.tolm && !m.bg2 && !m.iwdee,
        "TUTU" => m.tutu && !m.ttsc,
        "TUTU_TOTSC" | "TUTU+TOTSC" => m.tutu && m.ttsc,
        "BGT" => m.bgt,
        "CA" => m.ca,
        "IWD-IN-BG2" | "IWD_IN_BG2" | "IWDINBG2" => m.bg2 && m.iwdinbg2,
        "BG2EE" => m.bg2ee && !m.eet,
        "BGEE" => m.bgee && !m.bg2ee && !m.eet,
        "IWDEE" => m.iwdee,
        "PSTEE" => m.pstee,
        "EET" => m.eet,
        other => return Err(format!("GAME_IS has no rule for {other}")),
    })
}

/// `GAME_IS`, `ENGINE_IS` or `GAME_INCLUDES` over the space-separated `names`, each marker file tested through
/// `exists`; `error` turns this module's own refusals into the caller's error type.
///
/// # Errors
/// A name without a rule, or what `exists` fails with.
pub fn game_predicate<E>(
    kind: Predicate,
    names: &str,
    exists: &mut dyn FnMut(&str) -> Result<bool, E>,
    error: impl Fn(String) -> E,
) -> Result<bool, E> {
    let list = match kind {
        Predicate::GameIs | Predicate::EngineIs => names.to_owned(),
        Predicate::GameIncludes => match names.to_ascii_uppercase().as_str() {
            "BG1" => "BG1 TOTSC TUTU TUTU_TOTSC BGT BGEE EET",
            "TOTSC" => "TOTSC TUTU_TOTSC BGT BGEE EET",
            "BG2" | "SOA" => "SOA TOB BGT BG2EE EET",
            "TOB" => "TOB BGT BG2EE EET",
            "PST" => "PST PSTEE",
            "IWD1" | "IWD" => "IWD HOW TOTLM IWD_IN_BG2 IWDEE",
            "HOW" => "HOW TOTLM IWD_IN_BG2 IWDEE",
            "TOTLM" => "TOTLM IWD_IN_BG2 IWDEE",
            "IWD2" => "IWD2",
            "CA" => "CA",
            other => return Err(error(format!("GAME_INCLUDES has no rule for {other}"))),
        }
        .to_owned(),
    };
    let m = markers(exists, !matches!(kind, Predicate::EngineIs))?;
    for name in list.split([' ', '\t']).filter(|n| !n.is_empty()) {
        if is(name, &m).map_err(&error)? {
            return Ok(true);
        }
    }
    Ok(false)
}
