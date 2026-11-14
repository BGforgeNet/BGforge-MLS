//! Installed animation declarations and stable, sparse INI output.

use formats_ie::ini::Document;
use serde::{Deserialize, Serialize};

/// Drawing declaration projected from an installed INI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationIni {
    #[serde(skip)]
    pub document: Document,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation_type: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resref_paperdoll: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor_specific: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub armor_max: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_bams: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub false_color: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quadrants: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_smooth: Option<bool>,
    pub weapon_overlays: Vec<String>,
}

impl AnimationIni {
    #[must_use]
    pub fn family(&self) -> Option<&str> {
        match (self.section.as_deref(), self.animation_type) {
            (Some("monster_layered"), Some(0x2000)) => Some("monster_layered_spell"),
            (section, _) => section,
        }
    }
}

// Installed declarations use parseInt semantics: a numeric prefix is a declaration even with trailing text.
fn integer(value: Option<&str>, radix: u32) -> Option<i64> {
    let text = value?.trim_start();
    let (negative, text) = if let Some(text) = text.strip_prefix('-') {
        (true, text)
    } else {
        (false, text.strip_prefix('+').unwrap_or(text))
    };
    let text = if radix == 16 {
        text.strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))
            .unwrap_or(text)
    } else {
        text
    };
    let digits: String = text.chars().take_while(|c| c.is_digit(radix)).collect();
    let magnitude = i64::from_str_radix(&digits, radix).ok()?;
    if negative {
        magnitude.checked_neg()
    } else {
        Some(magnitude)
    }
}

#[must_use]
pub fn read(bytes: &[u8]) -> AnimationIni {
    let document = Document::decode(bytes);
    let section = document
        .sections
        .iter()
        .find(|s| !matches!(s.as_str(), "general" | "sounds"))
        .cloned();
    let drawing = |key: &str| section.as_ref().and_then(|s| document.value(s, key));
    let upper = |key: &str| drawing(key).filter(|s| !s.is_empty()).map(str::to_uppercase);
    let flag = |key: &str| drawing(key).map(|s| s != "0");
    AnimationIni {
        animation_type: integer(document.value("general", "animation_type"), 16),
        resref: upper("resref"),
        resref_paperdoll: upper("resref_paperdoll"),
        armor_base: upper("resref_armor_base"),
        armor_specific: upper("resref_armor_specific"),
        armor_max: integer(drawing("armor_max_code"), 10),
        split_bams: flag("split_bams"),
        false_color: flag("false_color"),
        quadrants: integer(drawing("quadrants"), 10),
        new_palette: document
            .value("general", "new_palette")
            .filter(|s| !s.is_empty())
            .map(str::to_uppercase),
        path_smooth: flag("path_smooth"),
        weapon_overlays: ["resref_weapon1", "resref_weapon2"]
            .iter()
            .filter_map(|key| upper(key).and_then(|s| s.chars().next().map(|c| c.to_string())))
            .collect(),
        section,
        document,
    }
}

/// Sparse output declaration. Unspecified keys are absent rather than defaulted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Declaration {
    pub section: String,
    pub animation_type: Option<i64>,
    pub resref: String,
    pub resref_paperdoll: Option<String>,
    pub armor_max: Option<i64>,
    pub armor_base: Option<String>,
    pub armor_specific: Option<String>,
    pub split_bams: Option<bool>,
    pub mirror: Option<bool>,
    pub false_color: Option<bool>,
    pub quadrants: Option<i64>,
    pub new_palette: Option<String>,
}

impl Declaration {
    #[must_use]
    pub fn write(&self) -> String {
        let mut lines = vec!["[general]".to_owned()];
        let mut line = |key: &str, value: Option<String>| {
            if let Some(value) = value {
                lines.push(format!("{key}={value}"));
            }
        };
        line("animation_type", self.animation_type.map(|n| format!("{n:x}")));
        line("new_palette", self.new_palette.clone());
        lines.push(String::new());
        lines.push(format!("[{}]", self.section));
        lines.push(format!("resref={}", self.resref));
        let mut line = |key: &str, value: Option<String>| {
            if let Some(value) = value {
                lines.push(format!("{key}={value}"));
            }
        };
        line("resref_paperdoll", self.resref_paperdoll.clone());
        line("armor_max_code", self.armor_max.map(|n| n.to_string()));
        line("resref_armor_base", self.armor_base.clone());
        line("resref_armor_specific", self.armor_specific.clone());
        line("split_bams", self.split_bams.map(|v| u8::from(v).to_string()));
        line("mirror", self.mirror.map(|v| u8::from(v).to_string()));
        line("false_color", self.false_color.map(|v| u8::from(v).to_string()));
        line("quadrants", self.quadrants.map(|n| n.to_string()));
        lines.push(String::new());
        lines.join("\n")
    }
}
