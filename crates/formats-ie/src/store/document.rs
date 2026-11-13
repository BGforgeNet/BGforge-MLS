//! Format dispatch for a journal state.
use super::{AbilityDoc, Failure, Layout, Op, SectionLayout, SectionState, apply, layout, no_section, place, refused};
use crate::{
    cre,
    diagnostic::{Diagnostic, SectionId},
    eff,
    record::Value,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Doc {
    AbilityEffects(AbilityDoc),
    Effect(eff::Doc),
    Creature(cre::BoundaryDoc),
}

impl Doc {
    pub(super) fn format(&self) -> &'static str {
        match self {
            Self::AbilityEffects(doc) => doc.format(),
            Self::Effect(_) => "eff",
            Self::Creature(_) => "cre",
        }
    }
    pub(super) fn bytes(&self) -> &[u8] {
        match self {
            Self::AbilityEffects(doc) => doc.bytes(),
            Self::Effect(doc) => doc.bytes(),
            Self::Creature(doc) => doc.bytes(),
        }
    }
    pub(super) fn structure_editable(&self) -> bool {
        match self {
            Self::AbilityEffects(doc) => doc.structure_editable(),
            Self::Effect(doc) => doc.readable(),
            Self::Creature(doc) => doc.structure_editable(),
        }
    }
    pub(super) fn validate(&self) -> Vec<Diagnostic> {
        match self {
            Self::AbilityEffects(doc) => doc.validate(),
            Self::Effect(doc) => doc.validate(),
            Self::Creature(doc) => doc.validate(),
        }
    }
    pub(super) fn encode(&self) -> Result<Vec<u8>, Diagnostic> {
        match self {
            Self::AbilityEffects(doc) => doc.encode(),
            Self::Effect(doc) => doc.encode(),
            Self::Creature(doc) => doc.encode(),
        }
    }
    pub(super) fn layout(&self) -> Layout {
        match self {
            Self::AbilityEffects(doc) => layout(doc),
            Self::Creature(doc) => doc.layout(),
            Self::Effect(doc) => {
                let [header, effect] = eff::sections();
                Layout {
                    sections: vec![
                        SectionLayout {
                            info: header,
                            state: SectionState::Readable { offset: 0, count: 1 },
                        },
                        SectionLayout {
                            info: effect,
                            state: doc.effects(),
                        },
                    ],
                    effect_ranges: Vec::new(),
                    structure_editable: doc.readable(),
                }
            }
        }
    }
    pub(super) fn get(&self, section: u32, index: usize, name: &str) -> Result<Value, Failure> {
        match self {
            Self::AbilityEffects(doc) => doc.get(place(doc.label(), section, index)?, name),
            Self::Effect(doc) => doc.get(eff_section(section)?, index, name),
            Self::Creature(doc) => doc.get(section, index, name),
        }
        .map_err(refused)
    }
    pub(super) fn set(&mut self, section: u32, index: usize, name: &str, value: &Value) -> Result<(), Failure> {
        match self {
            Self::AbilityEffects(doc) => doc.set(place(doc.label(), section, index)?, name, value),
            Self::Effect(doc) => doc.set(eff_section(section)?, index, name, value),
            Self::Creature(doc) => doc.set(section, index, name, value),
        }
        .map_err(refused)
    }
    pub(super) fn apply(&mut self, op: &Op) -> Result<Option<usize>, Failure> {
        match self {
            Self::AbilityEffects(doc) => apply(doc, op),
            Self::Creature(doc) => doc.apply(op),
            Self::Effect(_) => Err(Failure::BadInput(
                "EFF has fixed records and takes no structure operations".into(),
            )),
        }
    }
}

fn eff_section(section: u32) -> Result<SectionId, Failure> {
    match section {
        0 => Ok(SectionId::Header),
        1 => Ok(SectionId::Effects),
        _ => Err(no_section("EFF", section)),
    }
}
