//! Infinity Engine action names and filename semantics.

use image_core::animation_set::{ActionEntry, ActionId, ActionRef, ActionScheme, decode_action};

macro_rules! entry {
    ($code:literal, $id:ident) => {
        ActionEntry {
            code: $code,
            id: ActionId::$id,
            detail: None,
        }
    };
    ($code:literal, $id:ident, $detail:literal) => {
        ActionEntry {
            code: $code,
            id: ActionId::$id,
            detail: Some($detail),
        }
    };
}

pub const CHARACTER: &[ActionEntry] = &[
    entry!("A1", Attack, "slash"),
    entry!("A2", Attack, "slash, 2-handed"),
    entry!("A3", Attack, "backslash"),
    entry!("A4", Attack, "backslash, 2-handed"),
    entry!("A5", Attack, "jab"),
    entry!("A6", Attack, "jab, 2-handed"),
    entry!("A7", Attack, "slash, two-weapon"),
    entry!("A8", Attack, "backslash, two-weapon"),
    entry!("A9", Attack, "jab, two-weapon"),
    entry!("CA", Spell),
    entry!("SA", Shoot, "bow"),
    entry!("SS", Shoot, "sling"),
    entry!("SX", Shoot, "crossbow"),
    entry!("G11", Walk),
    entry!("G1", Ready, "1-handed"),
    entry!("G12", Stand, "1-handed"),
    entry!("G13", Ready, "2-handed"),
    entry!("G14", GetHit),
    entry!("G15", Die),
    entry!("G16", Twitch),
    entry!("G17", Stand),
    entry!("G18", Stand),
    entry!("G19", Sleep),
    entry!("INV", Paperdoll),
];
pub const ACTION_CODES: &[ActionEntry] = &[
    entry!("WK", Walk),
    entry!("SD", Stand),
    entry!("SC", Ready),
    entry!("A1", Attack),
    entry!("A2", Attack),
    entry!("A3", Attack),
    entry!("A4", Shoot),
    entry!("CA", Spell),
    entry!("SP", Spell),
    entry!("GH", GetHit),
    entry!("DE", Die),
    entry!("TW", Twitch),
    entry!("GU", GetUp),
    entry!("SL", Sleep),
];

#[must_use]
pub fn decode(scheme: ActionScheme, code: &str) -> ActionRef {
    let entries = match scheme {
        ActionScheme::Character => CHARACTER,
        ActionScheme::ActionCodes => ACTION_CODES,
        ActionScheme::CycleNumbers | ActionScheme::FalloutCritter => &[],
    };
    decode_action(entries, scheme, code)
}

#[must_use]
pub fn character_own_band(code: &str) -> Option<usize> {
    match code {
        "G11" => Some(0),
        "G1" => Some(1),
        "G12" => Some(2),
        "G13" => Some(3),
        "G14" => Some(4),
        "G15" => Some(5),
        "G16" => Some(6),
        "G17" => Some(7),
        "G18" => Some(8),
        "G19" => Some(9),
        _ => None,
    }
}

#[must_use]
pub fn character_file_layout(code: &str) -> (usize, usize) {
    if let Some(at) = character_own_band(code) {
        (11, at)
    } else if code == "CA" {
        (8, 1)
    } else {
        (1, 0)
    }
}

#[must_use]
pub fn character_label(code: &str) -> String {
    let label = match code {
        "CA" => "Cast",
        "SA" => "Shoot (bow)",
        "SS" => "Shoot (sling)",
        "SX" => "Shoot (crossbow)",
        "INV" => "Inventory",
        "G11" => "Walk",
        "G1" => "Combat ready (1-handed)",
        "G12" => "Stand (1-handed)",
        "G13" => "Combat ready (2-handed)",
        "G14" => "Get hit",
        "G15" => "Die",
        "G16" => "Twitch",
        "G17" => "Stand 2",
        "G18" => "Stand 3",
        "G19" => "Sleep 1",
        _ => {
            return decode(ActionScheme::Character, code)
                .detail
                .map_or_else(|| code.into(), |detail| format!("Attack ({detail})"));
        }
    };
    label.into()
}
