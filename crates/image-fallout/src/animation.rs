//! Fallout critter action codes. Only the unarmed group is a neutral conversion target.

use image_core::animation_set::{ActionEntry, ActionId};

pub const CRITTER_ACTIONS: &[ActionEntry] = &[
    ActionEntry {
        code: "AA",
        id: ActionId::Stand,
        detail: None,
    },
    ActionEntry {
        code: "AB",
        id: ActionId::Walk,
        detail: None,
    },
    ActionEntry {
        code: "AL",
        id: ActionId::Spell,
        detail: None,
    },
    ActionEntry {
        code: "AO",
        id: ActionId::GetHit,
        detail: None,
    },
    ActionEntry {
        code: "AP",
        id: ActionId::GetHit,
        detail: None,
    },
    ActionEntry {
        code: "AQ",
        id: ActionId::Attack,
        detail: None,
    },
    ActionEntry {
        code: "AR",
        id: ActionId::Attack,
        detail: None,
    },
    ActionEntry {
        code: "AS",
        id: ActionId::Shoot,
        detail: None,
    },
    ActionEntry {
        code: "BA",
        id: ActionId::Die,
        detail: None,
    },
    ActionEntry {
        code: "BB",
        id: ActionId::Die,
        detail: None,
    },
    ActionEntry {
        code: "CH",
        id: ActionId::GetUp,
        detail: None,
    },
    ActionEntry {
        code: "CJ",
        id: ActionId::GetUp,
        detail: None,
    },
];
