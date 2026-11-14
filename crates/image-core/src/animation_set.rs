//! Game-neutral identity and action interpretation. Documents retain their own source provenance.

use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionScheme {
    Character,
    ActionCodes,
    CycleNumbers,
    FalloutCritter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionId {
    Walk,
    Stand,
    Ready,
    Attack,
    Shoot,
    Spell,
    GetHit,
    Die,
    Twitch,
    GetUp,
    Sleep,
    Paperdoll,
    Unpinned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionRef {
    pub scheme: ActionScheme,
    pub id: ActionId,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Facing {
    Ne,
    E,
    Se,
    Sw,
    W,
    Nw,
    N,
    S,
    Nne,
    Ene,
    Ese,
    Sse,
    Ssw,
    Wsw,
    Wnw,
    Nnw,
    #[serde(rename = "none")]
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Identity {
    pub source_id: i64,
    pub code: String,
    pub name: String,
    pub source_flavour: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_section: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Direction {
    pub facing: Facing,
    pub sequence_index: usize,
}

/// Ordered cycles deliberately carry no inferred compass claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Cycles {
    Directional {
        directions: Vec<Direction>,
    },
    Ordered {
        #[serde(rename = "sequenceIndices")]
        sequence_indices: Vec<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub label: String,
    pub action: ActionRef,
    pub resrefs: Vec<String>,
    pub band: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reversed: Option<bool>,
    pub cycles: Cycles,
}

/// A document can be shared between armour variants and between all actions drawing the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant<D> {
    pub armour: Option<i64>,
    pub files: Vec<(String, Rc<D>)>,
    pub actions: Vec<Action>,
}

/// The document type owns frames, raw source bytes and companion artifacts in its engine crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set<D> {
    pub identity: Identity,
    pub variants: Vec<Variant<D>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionEntry {
    pub code: &'static str,
    pub id: ActionId,
    pub detail: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DetailFate {
    Kept,
    Dropped,
    Assumed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionEncoding {
    pub code: String,
    pub detail: DetailFate,
}

#[must_use]
pub fn decode_action(entries: &[ActionEntry], scheme: ActionScheme, code: &str) -> ActionRef {
    let entry = entries.iter().find(|entry| entry.code == code);
    ActionRef {
        scheme,
        id: entry.map_or(ActionId::Unpinned, |e| e.id),
        code: code.into(),
        detail: entry.and_then(|e| e.detail.map(str::to_owned)),
    }
}

#[must_use]
pub fn encode_action(entries: &[ActionEntry], target: ActionScheme, action: &ActionRef) -> Vec<ActionEncoding> {
    let mut candidates = Vec::new();
    if action.id != ActionId::Unpinned {
        for entry in entries.iter().filter(|entry| entry.id == action.id) {
            let detail = match (action.detail.as_deref(), entry.detail) {
                (source, target) if source == target => DetailFate::Kept,
                (_, None) => DetailFate::Dropped,
                (None, _) => DetailFate::Assumed,
                (Some(_), Some(_)) => continue,
            };
            candidates.push(ActionEncoding {
                code: entry.code.into(),
                detail,
            });
        }
    }
    let own_meaning = decode_action(entries, target, &action.code).id;
    if action.scheme == target
        && (own_meaning == ActionId::Unpinned || own_meaning == action.id)
        && !candidates.iter().any(|entry| entry.code == action.code)
    {
        candidates.push(ActionEncoding {
            code: action.code.clone(),
            detail: DetailFate::Kept,
        });
    }
    // Stable sorting retains the engine table's preference among all other candidates.
    candidates.sort_by_key(|entry| entry.code != action.code);
    candidates
}
