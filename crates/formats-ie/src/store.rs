//! Open documents behind generation-tagged handles, each with a journal of its byte states for undo and redo: the
//! state a host boundary serves, with the boundary's numbering (sections by number, fields by spec name).
//!
//! A handle is a `u32`: the slot's generation in the high 16 bits, its index in the low 16. Freeing a slot bumps its
//! generation, so a stale handle fails with [`Failure::BadHandle`] instead of addressing the slot's next document
//! until the generation wraps, after 65536 frees of that slot.

use std::fmt;

use crate::cre;
use crate::diagnostic::{Code, Diagnostic, SectionId, Severity};
use crate::eff;
use crate::ie_common::{Doc as AbilityDoc, Owner, Place, SectionInfo, SectionState, Value};
use crate::itm;
use crate::record::no_record;
use crate::spl;

mod document;
use document::Doc;

/// The ITM section numbers a host addresses: positions in [`itm::sections`], which a test pins.
const HEADER: u32 = 0;
const ABILITIES: u32 = 1;
const EFFECTS: u32 = 2;

/// Why a store call did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The core declined; the diagnostics say why. Empty for an undo or redo with nothing to step to.
    Refused(Vec<Diagnostic>),
    /// The handle is freed, stale or never issued.
    BadHandle(u32),
    /// An argument the core cannot act on: an unknown format or section, an op the section does not take, a group
    /// opened twice or closed unopened, an undo or redo inside a group, a full handle table.
    BadInput(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(diagnostics) => {
                let messages: Vec<String> = diagnostics.iter().map(Diagnostic::to_string).collect();
                write!(f, "refused: {}", messages.join("; "))
            }
            Self::BadHandle(handle) => write!(f, "document handle {handle:#010x} is freed, stale or never issued"),
            Self::BadInput(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Failure {}

/// A format the store opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatInfo {
    /// The id [`Store::open`] takes: the lowercase extension.
    pub id: &'static str,
    /// The hash of the spec export the format's tables were generated from.
    pub spec_hash: &'static str,
    /// The sections; a section's number is its position.
    pub sections: Vec<SectionInfo>,
}

/// The formats this build serves.
#[must_use]
pub fn formats() -> Vec<FormatInfo> {
    vec![
        FormatInfo {
            id: "itm",
            spec_hash: itm::SPEC_HASH,
            sections: itm::sections().to_vec(),
        },
        FormatInfo {
            id: "spl",
            spec_hash: spl::SPEC_HASH,
            sections: spl::sections().to_vec(),
        },
        FormatInfo {
            id: "eff",
            spec_hash: eff::SPEC_HASH,
            sections: eff::sections().to_vec(),
        },
        FormatInfo {
            id: "cre",
            spec_hash: cre::SPEC_HASH,
            sections: cre::sections().to_vec(),
        },
    ]
}

/// The number a host addresses a section by, or `None` when the format does not have it.
#[must_use]
pub fn section_number(format: &str, id: SectionId) -> Option<u32> {
    formats()
        .into_iter()
        .find(|f| f.id == format)?
        .sections
        .iter()
        .position(|section| section.id == id)
        .and_then(|i| u32::try_from(i).ok())
}

/// Where a document's records lie right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Every section; a section's number is its position.
    pub sections: Vec<SectionLayout>,
    /// The run of the flat effect list each owner stores, the header's first.
    pub effect_ranges: Vec<EffectRange>,
    /// False while any section is unreadable; structure operations are refused then.
    pub structure_editable: bool,
}

/// One section of a [`Layout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionLayout {
    /// Which section, and its record size.
    pub info: SectionInfo,
    /// Where its records lie; the header is one record at offset 0.
    pub state: SectionState,
}

/// A run of the flat effect list and the record that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectRange {
    /// The owner's section number: the header's, or the abilities'.
    pub owner_section: u32,
    /// The owner's index in its section; 0 for the header.
    pub owner_index: usize,
    /// The first effect, as stored.
    pub start: usize,
    /// The number of effects, as stored.
    pub count: usize,
}

/// A structure operation, in a host's numbering. A child operation names the owning record and the child section;
/// positions are indexes within the section, or within the owner's range for a child section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Append a zeroed record to `section`.
    Add {
        /// The section.
        section: u32,
    },
    /// Insert a zeroed record at position `at` of `section`.
    Insert {
        /// The section.
        section: u32,
        /// The position; the record count appends.
        at: usize,
    },
    /// Remove record `index` and, for a record that owns a range, the children it owns.
    Remove {
        /// The section.
        section: u32,
        /// The record.
        index: usize,
    },
    /// Insert a copy of record `index` right after it, children included.
    Duplicate {
        /// The section.
        section: u32,
        /// The record.
        index: usize,
    },
    /// Move record `index` to position `to`; an effect stays inside its owner's range.
    Reorder {
        /// The section.
        section: u32,
        /// The record, a flat index for effects.
        index: usize,
        /// The position it moves to, a flat index for effects.
        to: usize,
    },
    /// Append a zeroed child record to the owner's range of `section`.
    AddChild {
        /// The owner's section.
        owner_section: u32,
        /// The owner's index in its section.
        owner_index: usize,
        /// The child section.
        section: u32,
    },
    /// Insert a zeroed child record at position `at` of the owner's range of `section`.
    InsertChild {
        /// The owner's section.
        owner_section: u32,
        /// The owner's index in its section.
        owner_index: usize,
        /// The child section.
        section: u32,
        /// The position within the owner's range; its count appends.
        at: usize,
    },
}

/// What a host shows of a document's journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalState {
    /// Whether the journal position differs from the one [`Store::mark_saved`] recorded, initially the open.
    pub dirty: bool,
    /// Whether there is a step to undo.
    pub can_undo: bool,
    /// Whether there is a step to redo.
    pub can_redo: bool,
}

/// One open document and its journal: the states before the current one, and those an undo stepped back from.
#[derive(Debug)]
struct Entry {
    current: Doc,
    past: Vec<Doc>,
    future: Vec<Doc>,
    /// The journal position (`past.len()`) `mark_saved` recorded; `None` once a new step dropped that state.
    saved: Option<usize>,
    /// While a group is open: whether its one step has been recorded yet.
    group: Option<bool>,
}

impl Entry {
    const fn new(doc: Doc) -> Self {
        Self {
            current: doc,
            past: Vec::new(),
            future: Vec::new(),
            saved: Some(0),
            group: None,
        }
    }

    /// Runs a change on the current state and journals it when it succeeds. A refused change leaves the state as it
    /// was: every operation and setter refuses without changing anything, and restoring the copy keeps that true
    /// whatever `change` does.
    fn change<T>(&mut self, change: impl FnOnce(&mut Doc) -> Result<T, Failure>) -> Result<T, Failure> {
        let before = self.current.clone();
        match change(&mut self.current) {
            Ok(out) => {
                self.record(before);
                Ok(out)
            }
            Err(failure) => {
                self.current = before;
                Err(failure)
            }
        }
    }

    /// Records `before` as the state a new step undoes to; inside a group whose step exists, the step grows.
    fn record(&mut self, before: Doc) {
        if self.group == Some(true) {
            return;
        }
        let position = self.past.len();
        if self.saved.is_some_and(|saved| saved > position) {
            self.saved = None;
        }
        self.future.clear();
        self.past.push(before);
        if self.group.is_some() {
            self.group = Some(true);
        }
    }

    fn step(&mut self, back: bool) -> Result<(), Failure> {
        if self.group.is_some() {
            return Err(Failure::BadInput(
                "a group is open on this document; end it before undo or redo".to_owned(),
            ));
        }
        let (from, to) = if back {
            (&mut self.past, &mut self.future)
        } else {
            (&mut self.future, &mut self.past)
        };
        let state = from.pop().ok_or(Failure::Refused(Vec::new()))?;
        to.push(std::mem::replace(&mut self.current, state));
        Ok(())
    }
}

#[derive(Debug)]
struct Slot {
    generation: u16,
    entry: Option<Entry>,
}

/// The open documents of one host, single-threaded.
#[derive(Debug, Default)]
pub struct Store {
    slots: Vec<Slot>,
    free: Vec<u16>,
}

impl Store {
    /// An empty store.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    /// Opens `bytes` as a document of `format`, returning its handle and every finding of the read. Refuses only
    /// bytes that are not a file of the format at all; any other fault is a diagnostic beside the opened document.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] for a format this build does not serve or a full handle table;
    /// [`Failure::Refused`] with one `not-format` diagnostic for bytes that are not the format.
    pub fn open(&mut self, format: &str, bytes: &[u8]) -> Result<(u32, Vec<Diagnostic>), Failure> {
        let (doc, diagnostics) = decode(format, bytes)?;
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                let index = u16::try_from(self.slots.len()).map_err(|_| {
                    Failure::BadInput(format!(
                        "{} documents are open, the most a store holds",
                        self.slots.len()
                    ))
                })?;
                self.slots.push(Slot {
                    generation: 0,
                    entry: None,
                });
                index
            }
        };
        // `index` is a slot just pushed or one `free` released, so it exists.
        let slot = &mut self.slots[usize::from(index)];
        slot.entry = Some(Entry::new(doc));
        Ok((handle(slot.generation, index), diagnostics))
    }

    /// Frees a document; its handle is dead from here on, whatever later reuses the slot.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn free(&mut self, handle: u32) -> Result<(), Failure> {
        let (generation, index) = split(handle);
        let slot = self
            .slots
            .get_mut(usize::from(index))
            .filter(|slot| slot.generation == generation && slot.entry.is_some())
            .ok_or(Failure::BadHandle(handle))?;
        slot.entry = None;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(index);
        Ok(())
    }

    /// The working bytes.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn bytes(&self, handle: u32) -> Result<&[u8], Failure> {
        Ok(self.entry(handle)?.current.bytes())
    }

    /// The format of an open document.
    /// # Errors
    /// Refuses a dead handle.
    pub fn format(&self, handle: u32) -> Result<&'static str, Failure> {
        Ok(self.entry(handle)?.current.format())
    }

    /// Where the document's records lie.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn layout(&self, handle: u32) -> Result<Layout, Failure> {
        Ok(self.entry(handle)?.current.layout())
    }

    /// A field of record `index` of `section`.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] for a section the format does not have; [`Failure::Refused`] with one diagnostic for
    /// an unknown field, a record that does not exist, or an unreadable section.
    pub fn get(&self, handle: u32, section: u32, index: usize, name: &str) -> Result<Value, Failure> {
        let doc = &self.entry(handle)?.current;
        doc.get(section, index, name)
    }

    /// Sets a field of record `index` of `section`, one journal step.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] for a section the format does not have; [`Failure::Refused`] with one diagnostic, the
    /// document unchanged, for an unknown field, a record that does not exist, a structure or identity field, or a
    /// value that does not fit the field.
    pub fn set(&mut self, handle: u32, section: u32, index: usize, name: &str, value: &Value) -> Result<(), Failure> {
        self.entry_mut(handle)?
            .change(|doc| doc.set(section, index, name, value))
    }

    /// Runs a structure operation, one journal step. Returns the index of the record it created: the flat index,
    /// within its section, for add, insert, duplicate, addChild and insertChild.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] for a section the format does not have or an op its section does not take;
    /// [`Failure::Refused`] with one diagnostic, the document unchanged, when a section is unreadable, a record or
    /// owner does not exist, the effect ranges would stop tiling the effect list, or a count or offset field could
    /// not hold the result.
    pub fn op(&mut self, handle: u32, op: &Op) -> Result<Option<usize>, Failure> {
        self.entry_mut(handle)?.change(|doc| doc.apply(op))
    }

    /// Every finding about the document as it stands.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn validate(&self, handle: u32) -> Result<Vec<Diagnostic>, Failure> {
        Ok(self.entry(handle)?.current.validate())
    }

    /// The document encoded canonically: header, then each section in topology order, with the derived offsets and
    /// counts recomputed and every other byte as decoded or set.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with every error diagnostic while a section is unreadable, or with the encoder's
    /// diagnostic when a count field cannot hold the document.
    pub fn write(&self, handle: u32) -> Result<Vec<u8>, Failure> {
        let doc = &self.entry(handle)?.current;
        doc.encode().map_err(|error| {
            if doc.structure_editable() {
                Failure::Refused(vec![error])
            } else {
                Failure::Refused(
                    doc.validate()
                        .into_iter()
                        .filter(|d| d.severity == Severity::Error)
                        .collect(),
                )
            }
        })
    }

    /// Replaces the document with a fresh read of `bytes`, one journal step. Returns every finding of the read.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with one `not-format` diagnostic, the document unchanged, for bytes that are not the
    /// format.
    pub fn replace_bytes(&mut self, handle: u32, bytes: &[u8]) -> Result<Vec<Diagnostic>, Failure> {
        let entry = self.entry_mut(handle)?;
        let (doc, diagnostics) = decode(entry.current.format(), bytes)?;
        entry.change(|current| {
            *current = doc;
            Ok(())
        })?;
        Ok(diagnostics)
    }

    /// Opens a group: the changes until [`Store::group_end`] are one journal step.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] when a group is already open on the document.
    pub fn group_begin(&mut self, handle: u32) -> Result<(), Failure> {
        let entry = self.entry_mut(handle)?;
        if entry.group.is_some() {
            return Err(Failure::BadInput("a group is already open on this document".to_owned()));
        }
        entry.group = Some(false);
        Ok(())
    }

    /// Closes the open group. A group in which nothing changed leaves no step.
    ///
    /// # Errors
    ///
    /// [`Failure::BadInput`] when no group is open on the document.
    pub fn group_end(&mut self, handle: u32) -> Result<(), Failure> {
        let entry = self.entry_mut(handle)?;
        entry
            .group
            .take()
            .map(|_| ())
            .ok_or_else(|| Failure::BadInput("no group is open on this document".to_owned()))
    }

    /// Restores the working bytes as they were before the last step.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with no diagnostics when there is nothing to undo; [`Failure::BadInput`] inside a group.
    pub fn undo(&mut self, handle: u32) -> Result<(), Failure> {
        self.entry_mut(handle)?.step(true)
    }

    /// Restores the working bytes as they were after the last undone step.
    ///
    /// # Errors
    ///
    /// [`Failure::Refused`] with no diagnostics when there is nothing to redo; [`Failure::BadInput`] inside a group.
    pub fn redo(&mut self, handle: u32) -> Result<(), Failure> {
        self.entry_mut(handle)?.step(false)
    }

    /// Whether the document is dirty, and whether it can undo and redo.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn journal(&self, handle: u32) -> Result<JournalState, Failure> {
        let entry = self.entry(handle)?;
        Ok(JournalState {
            dirty: entry.saved != Some(entry.past.len()),
            can_undo: !entry.past.is_empty(),
            can_redo: !entry.future.is_empty(),
        })
    }

    /// Records the current journal position as the saved one.
    ///
    /// # Errors
    ///
    /// [`Failure::BadHandle`] for a dead handle.
    pub fn mark_saved(&mut self, handle: u32) -> Result<(), Failure> {
        let entry = self.entry_mut(handle)?;
        entry.saved = Some(entry.past.len());
        Ok(())
    }

    fn entry(&self, handle: u32) -> Result<&Entry, Failure> {
        let (generation, index) = split(handle);
        self.slots
            .get(usize::from(index))
            .filter(|slot| slot.generation == generation)
            .and_then(|slot| slot.entry.as_ref())
            .ok_or(Failure::BadHandle(handle))
    }

    fn entry_mut(&mut self, handle: u32) -> Result<&mut Entry, Failure> {
        let (generation, index) = split(handle);
        self.slots
            .get_mut(usize::from(index))
            .filter(|slot| slot.generation == generation)
            .and_then(|slot| slot.entry.as_mut())
            .ok_or(Failure::BadHandle(handle))
    }
}

fn handle(generation: u16, index: u16) -> u32 {
    (u32::from(generation) << 16) | u32::from(index)
}

/// A handle's generation and slot index.
fn split(handle: u32) -> (u16, u16) {
    let [a, b, c, d] = handle.to_le_bytes();
    (u16::from_le_bytes([c, d]), u16::from_le_bytes([a, b]))
}

fn refused(diagnostic: Diagnostic) -> Failure {
    Failure::Refused(vec![diagnostic])
}

fn decode(format: &str, bytes: &[u8]) -> Result<(Doc, Vec<Diagnostic>), Failure> {
    if format == "cre" {
        return cre::BoundaryDoc::decode(bytes)
            .map(|(doc, findings)| (Doc::Creature(doc), findings))
            .map_err(|error| refused(Diagnostic::error(Code::NotFormat, None, error.to_string())));
    }
    match format {
        "itm" => itm::decode(bytes).map(|(doc, findings)| (Doc::AbilityEffects(doc), findings)),
        "spl" => spl::decode(bytes).map(|(doc, findings)| (Doc::AbilityEffects(doc), findings)),
        "eff" => eff::decode(bytes).map(|(doc, findings)| (Doc::Effect(doc), findings)),
        _ => {
            return Err(Failure::BadInput(format!(
                "unknown format {format:?}; this core opens \"itm\", \"spl\", \"eff\" and \"cre\""
            )));
        }
    }
    .map_err(|refusal| refused(Diagnostic::error(Code::NotFormat, None, refusal.to_string())))
}

fn layout(doc: &AbilityDoc) -> Layout {
    let [header, abilities, effects] = doc.sections();
    let sections = vec![
        SectionLayout {
            info: header,
            state: SectionState::Readable { offset: 0, count: 1 },
        },
        SectionLayout {
            info: abilities,
            state: doc.abilities(),
        },
        SectionLayout {
            info: effects,
            state: doc.effects(),
        },
    ];
    let effect_ranges = doc
        .effect_ranges()
        .into_iter()
        .map(|(owner, start, count)| {
            let (owner_section, owner_index) = match owner {
                Owner::Equipping => (HEADER, 0),
                Owner::Ability(i) => (ABILITIES, i),
            };
            EffectRange {
                owner_section,
                owner_index,
                start,
                count,
            }
        })
        .collect();
    Layout {
        sections,
        effect_ranges,
        structure_editable: doc.structure_editable(),
    }
}

fn no_section(format: &str, section: u32) -> Failure {
    Failure::BadInput(format!("an {format} has no section {section}"))
}

fn place(format: &str, section: u32, index: usize) -> Result<Place, Failure> {
    match section {
        HEADER if index == 0 => Ok(Place::Header),
        HEADER => Err(refused(no_record(SectionId::Header, index, 1))),
        ABILITIES => Ok(Place::Ability(index)),
        EFFECTS => Ok(Place::Effect(index)),
        _ => Err(no_section(format, section)),
    }
}

/// The owner a child operation names. The header owns the equipping effects; ability `n` owns its own.
fn owner(format: &str, owner_section: u32, owner_index: usize, child: u32) -> Result<Owner, Failure> {
    if child != EFFECTS {
        return Err(Failure::BadInput(format!(
            "section {child} is no child section of an {format}; the effects are section {EFFECTS}"
        )));
    }
    match owner_section {
        HEADER if owner_index == 0 => Ok(Owner::Equipping),
        HEADER => Err(refused(no_record(SectionId::Header, owner_index, 1))),
        ABILITIES => Ok(Owner::Ability(owner_index)),
        EFFECTS => Err(Failure::BadInput(format!(
            "section {EFFECTS} owns no records; the owners are sections {HEADER} and {ABILITIES}"
        ))),
        _ => Err(no_section(format, owner_section)),
    }
}

/// Runs `op` on an ITM. An add or insert on the effects has no owner to grow, so it is `addChild` or `insertChild`;
/// the header is one record and takes no list operation.
fn apply(doc: &mut AbilityDoc, op: &Op) -> Result<Option<usize>, Failure> {
    let format = doc.label();
    let created = |result: Result<usize, Diagnostic>| result.map(Some).map_err(refused);
    let done = |result: Result<(), Diagnostic>| result.map(|()| None).map_err(refused);
    let unsupported = |name: &str, section: u32| match section {
        HEADER | ABILITIES | EFFECTS => Failure::BadInput(format!("section {section} of an {format} takes no {name}")),
        _ => no_section(format, section),
    };
    match *op {
        Op::Add { section: ABILITIES } => {
            // An unreadable section refuses the insert whatever the position.
            let count = match doc.abilities() {
                SectionState::Readable { count, .. } => count,
                SectionState::Unreadable => 0,
            };
            created(doc.insert_ability(count))
        }
        Op::Insert { section: ABILITIES, at } => created(doc.insert_ability(at)),
        Op::Remove {
            section: ABILITIES,
            index,
        } => done(doc.remove_ability(index)),
        Op::Remove {
            section: EFFECTS,
            index,
        } => done(doc.remove_effect(index)),
        Op::Duplicate {
            section: ABILITIES,
            index,
        } => created(doc.duplicate_ability(index)),
        Op::Duplicate {
            section: EFFECTS,
            index,
        } => created(doc.duplicate_effect(index)),
        Op::Reorder {
            section: ABILITIES,
            index,
            to,
        } => done(doc.move_ability(index, to)),
        Op::Reorder {
            section: EFFECTS,
            index,
            to,
        } => done(doc.move_effect(index, to)),
        Op::AddChild {
            owner_section,
            owner_index,
            section,
        } => created(doc.add_effect(owner(format, owner_section, owner_index, section)?)),
        Op::InsertChild {
            owner_section,
            owner_index,
            section,
            at,
        } => created(doc.insert_effect(owner(format, owner_section, owner_index, section)?, at)),
        Op::Add { section } => Err(unsupported("add", section)),
        Op::Insert { section, .. } => Err(unsupported("insert", section)),
        Op::Remove { section, .. } => Err(unsupported("remove", section)),
        Op::Duplicate { section, .. } => Err(unsupported("duplicate", section)),
        Op::Reorder { section, .. } => Err(unsupported("reorder", section)),
    }
}

#[cfg(test)]
mod tests {
    use super::{ABILITIES, EFFECTS, EffectRange, Failure, HEADER, JournalState, Op, Store, formats, section_number};
    use crate::diagnostic::{Code, SectionId, Severity};
    use crate::itm::{SectionState, Value, sections};

    /// Equipping effects [0, 1), ability 0 effects [1, 3), ability 1 effects [3, 4); canonical.
    const ITM: &[u8] = include_bytes!("../tests/fixtures/two-abilities.itm");

    fn open(store: &mut Store) -> u32 {
        let (handle, diagnostics) = store.open("itm", ITM).unwrap();
        assert_eq!(diagnostics, vec![]);
        handle
    }

    fn price(store: &Store, handle: u32) -> Value {
        store.get(handle, HEADER, 0, "price").unwrap()
    }

    fn codes(failure: Result<impl std::fmt::Debug, Failure>) -> Vec<Code> {
        match failure {
            Err(Failure::Refused(diagnostics)) => diagnostics.iter().map(|d| d.code).collect(),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    fn bad_input<T: std::fmt::Debug>(result: Result<T, Failure>) -> String {
        match result {
            Err(Failure::BadInput(message)) => message,
            other => panic!("expected bad input, got {other:?}"),
        }
    }

    const fn journal(dirty: bool, can_undo: bool, can_redo: bool) -> JournalState {
        JournalState {
            dirty,
            can_undo,
            can_redo,
        }
    }

    #[test]
    fn the_section_numbers_are_the_positions_of_the_itm_sections() {
        let ids: Vec<SectionId> = sections().iter().map(|s| s.id).collect();
        assert_eq!(ids, [SectionId::Header, SectionId::Abilities, SectionId::Effects]);
        assert_eq!(
            [HEADER, ABILITIES, EFFECTS].map(Some),
            [SectionId::Header, SectionId::Abilities, SectionId::Effects].map(|id| section_number("itm", id))
        );
        assert_eq!(section_number("itm", SectionId::Items), None);
        let sizes: Vec<usize> = formats()[0].sections.iter().map(|s| s.record_size).collect();
        assert_eq!(sizes, [114, 56, 48]);
    }

    #[test]
    fn handles_pack_the_generation_above_the_slot_and_go_stale_on_free() {
        let mut store = Store::new();
        let first = open(&mut store);
        let second = open(&mut store);
        assert_eq!((first, second), (0x0000_0000, 0x0000_0001));
        store.free(first).unwrap();
        assert_eq!(store.bytes(first), Err(Failure::BadHandle(first)));
        assert_eq!(store.free(first), Err(Failure::BadHandle(first)));
        // The freed slot is reused under the next generation; the old handle stays dead.
        let reused = open(&mut store);
        assert_eq!(reused, 0x0001_0000);
        assert_eq!(store.bytes(first), Err(Failure::BadHandle(first)));
        assert_eq!(store.bytes(reused).unwrap(), ITM);
        assert_eq!(store.bytes(0x0000_0002), Err(Failure::BadHandle(2)));
    }

    #[test]
    fn a_full_handle_table_refuses_the_next_open() {
        let mut store = Store::new();
        for _ in 0..=u16::MAX {
            store.open("itm", ITM).unwrap();
        }
        assert_eq!(
            bad_input(store.open("itm", ITM)),
            "65536 documents are open, the most a store holds"
        );
        store.free(0x0000_0007).unwrap();
        assert_eq!(store.open("itm", ITM).map(|(h, _)| h), Ok(0x0001_0007));
    }

    #[test]
    fn open_refuses_an_unknown_format_and_bytes_that_are_not_an_itm() {
        let mut store = Store::new();
        assert_eq!(
            bad_input(store.open("unknown", ITM)),
            "unknown format \"unknown\"; this core opens \"itm\", \"spl\", \"eff\" and \"cre\""
        );
        let Err(Failure::Refused(diagnostics)) = store.open("itm", b"CRE V1.0") else {
            panic!("non-ITM bytes opened");
        };
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            (diagnostics[0].severity, diagnostics[0].code, diagnostics[0].path),
            (Severity::Error, Code::NotFormat, None)
        );
        // Nothing was allocated for the refused opens.
        assert_eq!(open(&mut store), 0);
    }

    #[test]
    fn a_file_with_an_unreadable_section_opens_with_its_diagnostic_and_refuses_write_and_ops() {
        let mut store = Store::new();
        let mut bytes = ITM.to_vec();
        bytes.extend([0; 17]);
        let (handle, diagnostics) = store.open("itm", &bytes).unwrap();
        assert_eq!(
            diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            [Code::EffectsMisaligned]
        );
        let layout = store.layout(handle).unwrap();
        assert_eq!(layout.sections[2].state, SectionState::Unreadable);
        assert!(!layout.structure_editable);
        assert_eq!(codes(store.write(handle)), [Code::EffectsMisaligned]);
        assert_eq!(
            codes(store.op(handle, &Op::Add { section: ABILITIES })),
            [Code::SectionUnreadable]
        );
        // Fields of readable sections stay editable.
        store.set(handle, HEADER, 0, "price", &Value::Int(7)).unwrap();
        assert_eq!(price(&store, handle), Value::Int(7));
    }

    #[test]
    fn layout_lists_every_section_and_the_stored_effect_ranges() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let layout = store.layout(handle).unwrap();
        let states: Vec<SectionState> = layout.sections.iter().map(|s| s.state).collect();
        assert_eq!(
            states,
            [
                SectionState::Readable { offset: 0, count: 1 },
                SectionState::Readable { offset: 0x72, count: 2 },
                SectionState::Readable { offset: 0xe2, count: 4 },
            ]
        );
        let range = |owner_section, owner_index, start, count| EffectRange {
            owner_section,
            owner_index,
            start,
            count,
        };
        assert_eq!(
            layout.effect_ranges,
            [range(0, 0, 0, 1), range(1, 0, 1, 2), range(1, 1, 3, 1)]
        );
        assert!(layout.structure_editable);
    }

    #[test]
    fn get_and_set_address_records_by_section_number() {
        let mut store = Store::new();
        let handle = open(&mut store);
        assert_eq!(price(&store, handle), Value::Int(1234));
        assert_eq!(store.get(handle, ABILITIES, 1, "range"), Ok(Value::Int(6)));
        assert_eq!(store.get(handle, EFFECTS, 3, "opcode"), Ok(Value::Int(4)));
        store.set(handle, EFFECTS, 3, "opcode", &Value::Int(9)).unwrap();
        assert_eq!(store.get(handle, EFFECTS, 3, "opcode"), Ok(Value::Int(9)));
        assert_eq!(codes(store.get(handle, HEADER, 1, "price")), [Code::IndexOutOfRange]);
        assert_eq!(codes(store.get(handle, ABILITIES, 2, "range")), [Code::IndexOutOfRange]);
        assert_eq!(codes(store.get(handle, HEADER, 0, "nope")), [Code::UnknownField]);
        assert_eq!(bad_input(store.get(handle, 3, 0, "price")), "an ITM has no section 3");
    }

    #[test]
    fn a_refused_set_changes_nothing_and_leaves_no_step() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let refusals = [
            (HEADER, 0, "nope", Value::Int(1), Code::UnknownField),
            (ABILITIES, 2, "range", Value::Int(1), Code::IndexOutOfRange),
            (HEADER, 0, "extendedHeadersCount", Value::Int(1), Code::ReadOnly),
            (HEADER, 0, "price", Value::Chars(b"X".to_vec()), Code::WrongKind),
            (HEADER, 0, "price", Value::Int(-1), Code::OutOfRange),
            (
                HEADER,
                0,
                "inventoryIcon",
                Value::Chars(b"NINE_LONG".to_vec()),
                Code::Charset,
            ),
        ];
        for (section, index, name, value, code) in refusals {
            assert_eq!(codes(store.set(handle, section, index, name, &value)), [code], "{name}");
        }
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert_eq!(store.journal(handle), Ok(journal(false, false, false)));
    }

    #[test]
    fn undo_and_redo_restore_the_exact_bytes_and_flip_the_journal() {
        let mut store = Store::new();
        let handle = open(&mut store);
        assert_eq!(store.journal(handle), Ok(journal(false, false, false)));
        assert_eq!(store.undo(handle), Err(Failure::Refused(vec![])));
        store.set(handle, HEADER, 0, "price", &Value::Int(99)).unwrap();
        let changed = store.bytes(handle).unwrap().to_vec();
        assert_eq!(changed[0x34..0x38], 99_u32.to_le_bytes());
        assert_eq!(store.journal(handle), Ok(journal(true, true, false)));
        store.undo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert_eq!(store.journal(handle), Ok(journal(false, false, true)));
        store.redo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), changed);
        assert_eq!(store.journal(handle), Ok(journal(true, true, false)));
        assert_eq!(store.redo(handle), Err(Failure::Refused(vec![])));
    }

    #[test]
    fn undo_reverts_a_structure_op_with_its_layout() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let before = store.layout(handle).unwrap();
        assert_eq!(store.op(handle, &Op::Add { section: ABILITIES }), Ok(Some(2)));
        assert_eq!(
            store.layout(handle).unwrap().sections[1].state,
            SectionState::Readable { offset: 0x72, count: 3 }
        );
        store.undo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert_eq!(store.layout(handle), Ok(before));
    }

    #[test]
    fn a_new_step_drops_the_redo_states() {
        let mut store = Store::new();
        let handle = open(&mut store);
        store.set(handle, HEADER, 0, "price", &Value::Int(1)).unwrap();
        store.undo(handle).unwrap();
        store.set(handle, HEADER, 0, "price", &Value::Int(2)).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(true, true, false)));
        store.undo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), ITM);
    }

    #[test]
    fn dirty_follows_the_position_mark_saved_recorded() {
        let mut store = Store::new();
        let handle = open(&mut store);
        store.set(handle, HEADER, 0, "price", &Value::Int(1)).unwrap();
        store.mark_saved(handle).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(false, true, false)));
        store.undo(handle).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(true, false, true)));
        store.redo(handle).unwrap();
        assert_eq!(store.journal(handle).map(|j| j.dirty), Ok(false));
        // Undo past the saved state, then a different step: the saved state is gone from the journal, so no
        // position is clean any more, the open's included.
        store.undo(handle).unwrap();
        store.set(handle, HEADER, 0, "price", &Value::Int(2)).unwrap();
        assert_eq!(store.journal(handle).map(|j| j.dirty), Ok(true));
        store.undo(handle).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(true, false, true)));
    }

    #[test]
    fn a_group_is_one_step() {
        let mut store = Store::new();
        let handle = open(&mut store);
        store.group_begin(handle).unwrap();
        store.set(handle, HEADER, 0, "price", &Value::Int(5)).unwrap();
        let refused = store.set(handle, HEADER, 0, "nope", &Value::Int(5));
        assert_eq!(codes(refused), [Code::UnknownField]);
        store
            .op(
                handle,
                &Op::AddChild {
                    owner_section: HEADER,
                    owner_index: 0,
                    section: EFFECTS,
                },
            )
            .unwrap();
        assert_eq!(
            bad_input(store.undo(handle)),
            "a group is open on this document; end it before undo or redo"
        );
        assert_eq!(
            bad_input(store.group_begin(handle)),
            "a group is already open on this document"
        );
        store.group_end(handle).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(true, true, false)));
        store.undo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert_eq!(store.journal(handle), Ok(journal(false, false, true)));
        assert_eq!(bad_input(store.group_end(handle)), "no group is open on this document");
    }

    #[test]
    fn an_empty_group_leaves_no_step() {
        let mut store = Store::new();
        let handle = open(&mut store);
        store.group_begin(handle).unwrap();
        store.group_end(handle).unwrap();
        assert_eq!(store.journal(handle), Ok(journal(false, false, false)));
    }

    #[test]
    fn replace_bytes_is_a_fresh_read_and_one_step() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let mut bytes = ITM.to_vec();
        bytes.extend([0; 17]);
        let diagnostics = store.replace_bytes(handle, &bytes).unwrap();
        assert_eq!(
            diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            [Code::EffectsMisaligned]
        );
        assert_eq!(store.bytes(handle).unwrap(), bytes);
        assert!(!store.layout(handle).unwrap().structure_editable);
        assert_eq!(codes(store.replace_bytes(handle, b"short")), [Code::NotFormat]);
        assert_eq!(store.bytes(handle).unwrap(), bytes);
        store.undo(handle).unwrap();
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert!(store.layout(handle).unwrap().structure_editable);
    }

    #[test]
    fn write_of_a_canonical_document_is_its_bytes() {
        let mut store = Store::new();
        let handle = open(&mut store);
        assert_eq!(store.write(handle).unwrap(), ITM);
    }

    #[test]
    fn every_op_reaches_its_section_and_reports_the_record_it_created() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let header_child = |at| Op::InsertChild {
            owner_section: HEADER,
            owner_index: 0,
            section: EFFECTS,
            at,
        };
        let created = [
            (Op::Add { section: ABILITIES }, Some(2)),
            (
                Op::Insert {
                    section: ABILITIES,
                    at: 0,
                },
                Some(0),
            ),
            (
                Op::Duplicate {
                    section: ABILITIES,
                    index: 1,
                },
                Some(2),
            ),
            (
                Op::Duplicate {
                    section: EFFECTS,
                    index: 0,
                },
                Some(1),
            ),
            (
                Op::AddChild {
                    owner_section: ABILITIES,
                    owner_index: 0,
                    section: EFFECTS,
                },
                Some(2),
            ),
            (header_child(0), Some(0)),
            (
                Op::Reorder {
                    section: ABILITIES,
                    index: 0,
                    to: 3,
                },
                None,
            ),
            (
                Op::Reorder {
                    section: EFFECTS,
                    index: 0,
                    to: 2,
                },
                None,
            ),
            (
                Op::Remove {
                    section: EFFECTS,
                    index: 0,
                },
                None,
            ),
            (
                Op::Remove {
                    section: ABILITIES,
                    index: 0,
                },
                None,
            ),
        ];
        for (op, index) in created {
            assert_eq!(store.op(handle, &op), Ok(index), "{op:?}");
        }
        assert_eq!(store.journal(handle).map(|j| j.can_undo), Ok(true));
        assert_eq!(
            store.layout(handle).unwrap().sections[1].state,
            SectionState::Readable { offset: 0x72, count: 4 }
        );
    }

    #[test]
    fn an_op_a_section_does_not_take_is_bad_input_and_a_missing_owner_is_refused() {
        let mut store = Store::new();
        let handle = open(&mut store);
        let bad = [
            (Op::Add { section: EFFECTS }, "section 2 of an ITM takes no add"),
            (
                Op::Insert { section: HEADER, at: 0 },
                "section 0 of an ITM takes no insert",
            ),
            (
                Op::Remove {
                    section: HEADER,
                    index: 0,
                },
                "section 0 of an ITM takes no remove",
            ),
            (
                Op::Reorder {
                    section: 7,
                    index: 0,
                    to: 1,
                },
                "an ITM has no section 7",
            ),
            (
                Op::AddChild {
                    owner_section: ABILITIES,
                    owner_index: 0,
                    section: ABILITIES,
                },
                "section 1 is no child section of an ITM; the effects are section 2",
            ),
            (
                Op::AddChild {
                    owner_section: EFFECTS,
                    owner_index: 0,
                    section: EFFECTS,
                },
                "section 2 owns no records; the owners are sections 0 and 1",
            ),
        ];
        for (op, message) in bad {
            assert_eq!(bad_input(store.op(handle, &op)), message);
        }
        let missing = [
            Op::AddChild {
                owner_section: HEADER,
                owner_index: 1,
                section: EFFECTS,
            },
            Op::InsertChild {
                owner_section: ABILITIES,
                owner_index: 2,
                section: EFFECTS,
                at: 0,
            },
            Op::Duplicate {
                section: ABILITIES,
                index: 2,
            },
            Op::Reorder {
                section: EFFECTS,
                index: 1,
                to: 3,
            },
        ];
        for op in missing {
            assert_eq!(codes(store.op(handle, &op)), [Code::IndexOutOfRange], "{op:?}");
        }
        assert_eq!(store.bytes(handle).unwrap(), ITM);
        assert_eq!(store.journal(handle), Ok(journal(false, false, false)));
    }

    #[test]
    fn calls_on_a_dead_handle_fail_with_bad_handle() {
        let mut store = Store::new();
        let handle = open(&mut store);
        store.free(handle).unwrap();
        let dead = Failure::BadHandle(handle);
        assert_eq!(store.layout(handle), Err(dead.clone()));
        assert_eq!(store.get(handle, HEADER, 0, "price"), Err(dead.clone()));
        assert_eq!(store.set(handle, HEADER, 0, "price", &Value::Int(1)), Err(dead.clone()));
        assert_eq!(store.op(handle, &Op::Add { section: ABILITIES }), Err(dead.clone()));
        assert_eq!(store.write(handle), Err(dead.clone()));
        assert_eq!(store.undo(handle), Err(dead.clone()));
        assert_eq!(store.journal(handle), Err(dead.clone()));
        assert_eq!(
            dead.to_string(),
            "document handle 0x00000000 is freed, stale or never issued"
        );
    }
}
