//! Node-API binding of the core for mod scripts run under Node: an install's namespace; ITM, CRE, ARE and STO
//! documents behind numeric handles with their field access and structure operations; `dialog.tlk` appends and
//! `chitin.key` removals; staging, validation and placement. Every export catches a panic and throws it as a
//! JavaScript error, so a fault in the core cannot abort the Node process.

use std::path::Path;

use archive_ie::{FileSystem, Game, key::Key, resource_type, tlk::Tlk};
use formats_ie::{
    are, cre,
    diagnostic::{Diagnostic, Severity},
    itm, sto,
};
use fs_std::StdFs;
use install::{Component, Staging, place, target_for};
use napi::bindgen_prelude::{Buffer, Error, Result};
use napi_derive::napi;

/// Handles pack a slot index into the low bits and the slot's generation above them, so a handle kept after
/// `close` does not reach the document that later reuses its slot. 21 bits of index and 32 of generation stay
/// below 2^53, exact as a JavaScript number.
const INDEX_BITS: u32 = 21;
const INDEX_MASK: i64 = (1 << INDEX_BITS) - 1;

const ITM: u16 = 0x03ed;
const CRE: u16 = 0x03f1;
const ARE: u16 = 0x03f2;
const STO: u16 = 0x03f6;

/// The spec exports the core's tables come from, as the generated TypeScript API names them; open refuses an API
/// built from any other.
fn schema_hashes() -> String {
    format!(
        "itm:{},cre:{},are:{},sto:{}",
        itm::SPEC_HASH,
        cre::SPEC_HASH,
        are::SPEC_HASH,
        sto::SPEC_HASH
    )
}

fn fail(message: impl Into<String>) -> Error {
    Error::from_reason(message.into())
}

fn diagnostic_error(d: &Diagnostic) -> Error {
    fail(d.to_string())
}

fn type_of(ext: &str) -> Result<u16> {
    resource_type::type_of(ext).ok_or_else(|| fail(format!("unknown resource extension {ext:?}")))
}

/// A decoded document of one of the formats the core edits.
#[derive(Debug)]
enum Doc {
    Itm(itm::Doc),
    Cre(cre::Doc),
    Are(are::Doc),
    Sto(sto::Doc),
}

/// A field's value, as the four formats share it.
type Value = formats_ie::record::Value;

impl Doc {
    fn decode(ty: u16, bytes: &[u8], resref: &str) -> Result<Self> {
        let refused = |reason: String| fail(format!("{resref}: {reason}"));
        Ok(match ty {
            ITM => Self::Itm(itm::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            CRE => Self::Cre(cre::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            ARE => Self::Are(are::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            STO => Self::Sto(sto::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            other => return Err(fail(format!("type {other:#x} has no document in the core"))),
        })
    }

    /// The bytes a commit would write: an ITM's patched bytes, a CRE in the canonical layout, an ARE or STO as
    /// edited in place.
    fn encode(&self) -> Result<Vec<u8>> {
        match self {
            Self::Itm(doc) => Ok(doc.bytes().to_vec()),
            Self::Cre(doc) => doc.encode().map_err(|d| diagnostic_error(&d)),
            Self::Are(doc) => Ok(doc.encode()),
            Self::Sto(doc) => Ok(doc.encode()),
        }
    }

    fn get(&self, record: u32, index: u32, field: &str) -> Result<Value> {
        let index = index as usize;
        let bad = || fail(format!("record kind {record} does not exist in this format"));
        match self {
            Self::Itm(doc) => {
                let place = match record {
                    0 => itm::Place::Header,
                    1 => itm::Place::Ability(index),
                    2 => itm::Place::Effect(index),
                    _ => return Err(bad()),
                };
                doc.get(place, field)
            }
            Self::Cre(doc) => doc.get(cre_place(record, index).ok_or_else(bad)?, field),
            Self::Are(doc) => {
                let place = match record {
                    0 => are::Place::Header,
                    1 => are::Place::Container(index),
                    2 => are::Place::Item(index),
                    _ => return Err(bad()),
                };
                doc.get(place, field)
            }
            Self::Sto(doc) => {
                let place = match record {
                    0 => sto::Place::Header,
                    1 => sto::Place::Item(index),
                    _ => return Err(bad()),
                };
                doc.get(place, field)
            }
        }
        .map_err(|d| diagnostic_error(&d))
    }

    fn set(&mut self, record: u32, index: u32, field: &str, value: &Value) -> Result<()> {
        let index = index as usize;
        let bad = || fail(format!("record kind {record} does not exist in this format"));
        match self {
            Self::Itm(doc) => {
                let place = match record {
                    0 => itm::Place::Header,
                    1 => itm::Place::Ability(index),
                    2 => itm::Place::Effect(index),
                    _ => return Err(bad()),
                };
                doc.set(place, field, value)
            }
            Self::Cre(doc) => doc.set(cre_place(record, index).ok_or_else(bad)?, field, value),
            Self::Are(doc) => {
                let place = match record {
                    0 => are::Place::Header,
                    1 => are::Place::Container(index),
                    2 => are::Place::Item(index),
                    _ => return Err(bad()),
                };
                doc.set(place, field, value)
            }
            Self::Sto(doc) => {
                let place = match record {
                    0 => sto::Place::Header,
                    1 => sto::Place::Item(index),
                    _ => return Err(bad()),
                };
                doc.set(place, field, value)
            }
        }
        .map_err(|d| diagnostic_error(&d))
    }

    fn count(&self, record: u32) -> Result<u32> {
        let count = match (self, record) {
            (Self::Itm(doc), 1) => match doc.abilities() {
                itm::SectionState::Readable { count, .. } => Some(count),
                itm::SectionState::Unreadable => None,
            },
            (Self::Itm(doc), 2) => match doc.effects() {
                itm::SectionState::Readable { count, .. } => Some(count),
                itm::SectionState::Unreadable => None,
            },
            (Self::Cre(doc), r) => doc.count(
                cre_place(r, 0)
                    .and_then(cre_section)
                    .ok_or_else(|| fail(format!("record kind {r} has no count")))?,
            ),
            (Self::Are(doc), 1) => doc.container_count(),
            (Self::Are(doc), 2) => doc.item_count(),
            (Self::Sto(doc), 1) => doc.item_count(),
            _ => return Err(fail(format!("record kind {record} has no count in this format"))),
        };
        let count = count.ok_or_else(|| fail("the section lies outside the file"))?;
        u32::try_from(count).map_err(|_| fail(format!("{count} records do not fit a u32")))
    }

    fn findings(&self) -> Vec<Diagnostic> {
        match self {
            Self::Itm(doc) => doc.validate(),
            Self::Cre(doc) => doc.validate(),
            Self::Are(doc) => doc.validate(),
            Self::Sto(doc) => doc.validate(),
        }
    }
}

/// A CRE record kind: 0 the header, then known spells, memorization records, memorized spells, effects, items.
fn cre_place(record: u32, index: usize) -> Option<cre::Place> {
    let section = match record {
        0 => return Some(cre::Place::Header),
        1 => cre::Section::KnownSpells,
        2 => cre::Section::SpellMemInfo,
        3 => cre::Section::MemorizedSpells,
        4 => cre::Section::Effects,
        5 => cre::Section::Items,
        _ => return None,
    };
    Some(cre::Place::Record(section, index))
}

fn cre_section(place: cre::Place) -> Option<cre::Section> {
    match place {
        cre::Place::Header => None,
        cre::Place::Record(section, _) => Some(section),
    }
}

#[derive(Debug)]
struct OpenDoc {
    resref: String,
    ty: u16,
    /// The encoding at open: a commit writes only when the document's encoding differs from it.
    baseline: Vec<u8>,
    doc: Doc,
}

#[derive(Debug)]
struct Slot {
    generation: u32,
    doc: Option<OpenDoc>,
}

/// One open install, its open documents, the edited string table and KEY, and the component's staged writes.
#[napi]
#[derive(Debug)]
pub struct Core {
    game: Game<StdFs>,
    slots: Vec<Slot>,
    free: Vec<usize>,
    tlk: Option<(String, Tlk)>,
    key: Option<Key>,
    staging: Staging,
}

/// A finding as the runner prints it.
#[napi(object)]
#[derive(Debug)]
pub struct Finding {
    /// `error` or `warning`.
    pub severity: String,
    /// The finding's kebab-case code.
    pub code: String,
    /// Where it is, e.g. `abilities[1].attackType`.
    pub path: Option<String>,
    /// The message.
    pub message: String,
}

impl From<&Diagnostic> for Finding {
    fn from(d: &Diagnostic) -> Self {
        Self {
            severity: match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            }
            .to_owned(),
            code: d.code.as_str().to_owned(),
            path: d.path.map(|p| p.to_string()),
            message: d.message.clone(),
        }
    }
}

/// A creature item to add or put in place, with where it goes, as WeiDU's `ADD_CRE_ITEM` takes them.
#[napi(object)]
#[derive(Debug)]
pub struct ItemPlacement {
    /// The item's resref.
    pub resref: String,
    /// The three charge counts.
    pub charges: Vec<i64>,
    /// The item flags.
    pub flags: i64,
    /// Candidate slots; the first empty one is taken, or the first after its item moves to the inventory.
    pub slots: Vec<u32>,
    /// Into a weapon slot, make it the selected weapon.
    pub equip: bool,
    /// With `equip`, move the shield to the inventory first.
    pub two_handed: bool,
}

/// A staged document the validator refused.
#[napi(object)]
#[derive(Debug)]
pub struct Refusal {
    /// The resource.
    pub resref: String,
    /// Its type.
    pub r#type: u32,
    /// The first error.
    pub message: String,
}

/// The structural check placement runs over every staged document of a type the core reads: decode, then the
/// document's own validation; the first error refuses it. Types the core has no codec for pass.
fn validate_staged(ty: u16, bytes: &[u8]) -> std::result::Result<(), String> {
    if !matches!(ty, ITM | CRE | ARE | STO) {
        return Ok(());
    }
    let doc = Doc::decode(ty, bytes, "staged document").map_err(|e| e.reason)?;
    match doc.findings().into_iter().find(|d| d.severity == Severity::Error) {
        Some(error) => Err(error.to_string()),
        None => Ok(()),
    }
}

/// The export hashes the core's tables were generated from; the generated TypeScript API checks them at bind time.
#[napi(catch_unwind)]
pub fn schema_hash() -> String {
    schema_hashes()
}

/// A CRE's canonical encoding (decoded, then encoded in the core's layout), so two files that decode to the same
/// document compare equal; the install comparer's reader for creatures the TypeScript parser refuses.
#[napi(catch_unwind)]
pub fn cre_canonical(bytes: Buffer) -> Result<Buffer> {
    Doc::decode(CRE, &bytes, "creature")?.encode().map(Buffer::from)
}

/// Panics inside the addon, for the test that a panic reaches JavaScript as an exception. `resume_unwind` unwinds
/// as `panic!` does but skips the panic hook, so the passing test prints nothing.
#[napi(catch_unwind)]
pub fn panic_for_test() {
    std::panic::resume_unwind(Box::new("deliberate panic for the binding test"));
}

#[napi]
impl Core {
    /// Opens an install (`chitin.key`, its BIFs and `override`), once the caller's types are shown to come from the
    /// spec exports the core's tables were built from.
    #[napi(factory, catch_unwind)]
    pub fn open(game_dir: String, schema_hash: String) -> Result<Self> {
        let ours = schema_hashes();
        if schema_hash != ours {
            return Err(fail(format!(
                "the TypeScript API was generated from spec exports {schema_hash}, the addon's tables from {ours}: \
                 run `pnpm spec-export` and `pnpm core-node:build`"
            )));
        }
        let game = Game::open(StdFs, Path::new(&game_dir)).map_err(|e| fail(e.to_string()))?;
        Ok(Self {
            game,
            slots: Vec::new(),
            free: Vec::new(),
            tlk: None,
            key: None,
            staging: Staging::default(),
        })
    }

    /// The readable resources of a type, by resref, sorted.
    #[napi(catch_unwind)]
    pub fn list(&self, ext: String) -> Result<Vec<String>> {
        let ty = type_of(&ext)?;
        let mut names: Vec<String> = self
            .game
            .list()
            .into_iter()
            .filter(|r| r.ty == ty && self.game.can_read(&r.resref, ty))
            .map(|r| r.resref)
            .collect();
        names.sort();
        Ok(names)
    }

    /// Whether a resource can be read, as WeiDU's `FILE_EXISTS_IN_GAME` answers.
    #[napi(catch_unwind)]
    pub fn exists(&self, resref: String, ext: String) -> Result<bool> {
        Ok(self.game.can_read(&resref, type_of(&ext)?))
    }

    /// A resource's winning bytes: the staged ones once the mod staged it, as a WeiDU component's later
    /// `COPY_EXISTING` reads what an earlier one wrote to `override`.
    #[napi(catch_unwind)]
    pub fn read(&self, resref: String, ext: String) -> Result<Buffer> {
        self.current(&resref, type_of(&ext)?).map(Buffer::from)
    }

    fn current(&self, resref: &str, ty: u16) -> Result<Vec<u8>> {
        match self.staging.get(resref, ty) {
            Some(staged) => Ok(staged.bytes.clone()),
            None => self.game.read(resref, ty).map_err(|e| fail(e.to_string())),
        }
    }

    /// Opens an ITM, CRE, ARE or STO as a document, from its staged bytes when the mod staged it; the handle stays
    /// valid until `close`.
    #[napi(catch_unwind)]
    pub fn open_doc(&mut self, resref: String, ext: String) -> Result<i64> {
        let ty = type_of(&ext)?;
        let bytes = self.current(&resref, ty)?;
        let doc = Doc::decode(ty, &bytes, &resref)?;
        let baseline = doc.encode().unwrap_or(bytes);
        let open = OpenDoc {
            resref: resref.to_uppercase(),
            ty,
            baseline,
            doc,
        };
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                self.slots.push(Slot {
                    generation: 0,
                    doc: None,
                });
                self.slots.len() - 1
            }
        };
        if index > INDEX_MASK as usize {
            return Err(fail("too many open documents"));
        }
        let slot = &mut self.slots[index];
        slot.doc = Some(open);
        Ok((i64::from(slot.generation) << INDEX_BITS) | index as i64)
    }

    fn slot(&self, handle: i64) -> Result<&OpenDoc> {
        let (index, generation) = ((handle & INDEX_MASK) as usize, handle >> INDEX_BITS);
        self.slots
            .get(index)
            .filter(|slot| i64::from(slot.generation) == generation)
            .and_then(|slot| slot.doc.as_ref())
            .ok_or_else(|| fail(format!("document handle {handle} is closed or was never opened")))
    }

    fn slot_mut(&mut self, handle: i64) -> Result<&mut OpenDoc> {
        let (index, generation) = ((handle & INDEX_MASK) as usize, handle >> INDEX_BITS);
        self.slots
            .get_mut(index)
            .filter(|slot| i64::from(slot.generation) == generation)
            .and_then(|slot| slot.doc.as_mut())
            .ok_or_else(|| fail(format!("document handle {handle} is closed or was never opened")))
    }

    /// Closes a document; its handle is dead from here on, whatever later reuses the slot.
    #[napi(catch_unwind)]
    pub fn close(&mut self, handle: i64) -> Result<()> {
        self.slot(handle)?;
        let index = (handle & INDEX_MASK) as usize;
        let slot = &mut self.slots[index];
        slot.doc = None;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(index);
        Ok(())
    }

    /// An integer field.
    #[napi(catch_unwind)]
    pub fn get_int(&self, handle: i64, record: u32, index: u32, field: String) -> Result<i64> {
        match self.slot(handle)?.doc.get(record, index, &field)? {
            Value::Int(v) => Ok(v),
            other @ (Value::Chars(_) | Value::Ints(_)) => {
                Err(fail(format!("{field} is not an integer field: {other:?}")))
            }
        }
    }

    /// A string field, up to its first NUL; bytes outside ASCII come back as Latin-1 characters.
    #[napi(catch_unwind)]
    pub fn get_text(&self, handle: i64, record: u32, index: u32, field: String) -> Result<String> {
        match self.slot(handle)?.doc.get(record, index, &field)? {
            Value::Chars(bytes) => Ok(bytes.iter().map(|&b| char::from(b)).collect()),
            other @ (Value::Int(_) | Value::Ints(_)) => Err(fail(format!("{field} is not a string field: {other:?}"))),
        }
    }

    /// An array field's elements.
    #[napi(catch_unwind)]
    pub fn get_ints(&self, handle: i64, record: u32, index: u32, field: String) -> Result<Vec<i64>> {
        match self.slot(handle)?.doc.get(record, index, &field)? {
            Value::Ints(values) => Ok(values),
            other @ (Value::Int(_) | Value::Chars(_)) => Err(fail(format!("{field} is not an array field: {other:?}"))),
        }
    }

    /// Sets an integer field; a value outside the field's range is refused.
    #[napi(catch_unwind)]
    pub fn set_int(&mut self, handle: i64, record: u32, index: u32, field: String, value: i64) -> Result<()> {
        self.slot_mut(handle)?
            .doc
            .set(record, index, &field, &Value::Int(value))
    }

    /// Sets a string field; only printable ASCII without spaces, up to the field's width, is accepted.
    #[napi(catch_unwind)]
    pub fn set_text(&mut self, handle: i64, record: u32, index: u32, field: String, value: String) -> Result<()> {
        self.slot_mut(handle)?
            .doc
            .set(record, index, &field, &Value::Chars(value.into_bytes()))
    }

    /// Sets an array field's elements.
    #[napi(catch_unwind)]
    pub fn set_ints(&mut self, handle: i64, record: u32, index: u32, field: String, value: Vec<i64>) -> Result<()> {
        self.slot_mut(handle)?
            .doc
            .set(record, index, &field, &Value::Ints(value))
    }

    /// How many records of a kind the document holds; an unreadable section throws.
    #[napi(catch_unwind)]
    pub fn count(&self, handle: i64, record: u32) -> Result<u32> {
        self.slot(handle)?.doc.count(record)
    }

    fn itm(&mut self, handle: i64) -> Result<&mut itm::Doc> {
        match &mut self.slot_mut(handle)?.doc {
            Doc::Itm(doc) => Ok(doc),
            Doc::Cre(_) | Doc::Are(_) | Doc::Sto(_) => Err(fail("the document is not an ITM")),
        }
    }

    fn cre(&mut self, handle: i64) -> Result<&mut cre::Doc> {
        match &mut self.slot_mut(handle)?.doc {
            Doc::Cre(doc) => Ok(doc),
            Doc::Itm(_) | Doc::Are(_) | Doc::Sto(_) => Err(fail("the document is not a CRE")),
        }
    }

    /// Removes an ITM ability and the effects it owns.
    #[napi(catch_unwind)]
    pub fn remove_ability(&mut self, handle: i64, index: u32) -> Result<()> {
        self.itm(handle)?
            .remove_ability(index as usize)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Removes an ITM effect from the flat list and from its owner's range.
    #[napi(catch_unwind)]
    pub fn remove_effect(&mut self, handle: i64, index: u32) -> Result<()> {
        self.itm(handle)?
            .remove_effect(index as usize)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Adds a zeroed ITM effect at the end of an owner's range (`ability` absent: the equipping effects); returns
    /// its index in the flat list.
    #[napi(catch_unwind)]
    pub fn add_effect(&mut self, handle: i64, ability: Option<u32>) -> Result<u32> {
        let owner = ability.map_or(itm::Owner::Equipping, |a| itm::Owner::Ability(a as usize));
        let index = self.itm(handle)?.add_effect(owner).map_err(|d| diagnostic_error(&d))?;
        u32::try_from(index).map_err(|_| fail("effect index does not fit a u32"))
    }

    /// A creature's item slot: an item-table index, -1 for empty, or for the last two the selected weapon and its
    /// ability.
    #[napi(catch_unwind)]
    pub fn cre_slot(&mut self, handle: i64, slot: u32) -> Result<i64> {
        self.cre(handle)?.slot(slot as usize).map_err(|d| diagnostic_error(&d))
    }

    /// Sets a creature's item slot.
    #[napi(catch_unwind)]
    pub fn cre_set_slot(&mut self, handle: i64, slot: u32, value: i64) -> Result<()> {
        self.cre(handle)?
            .set_slot(slot as usize, value)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Removes a creature's item and relinks its slots.
    #[napi(catch_unwind)]
    pub fn cre_remove_item(&mut self, handle: i64, index: u32) -> Result<()> {
        self.cre(handle)?
            .remove_item(index as usize)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Adds an item as WeiDU's `ADD_CRE_ITEM` does; returns its index in the item table.
    #[napi(catch_unwind)]
    pub fn cre_add_item(&mut self, handle: i64, placement: ItemPlacement) -> Result<u32> {
        self.put_item(handle, &placement, false)
    }

    /// Replaces the item in the first occupied slot of the placement as WeiDU's `REPLACE_CRE_ITEM` does, or adds it
    /// when none holds one; returns its index in the item table.
    #[napi(catch_unwind)]
    pub fn cre_replace_item(&mut self, handle: i64, placement: ItemPlacement) -> Result<u32> {
        self.put_item(handle, &placement, true)
    }

    fn put_item(&mut self, handle: i64, placement: &ItemPlacement, replace: bool) -> Result<u32> {
        let [c1, c2, c3] = placement.charges[..] else {
            return Err(fail("an item takes exactly three charge counts"));
        };
        let item = cre::NewItem {
            resref: placement.resref.as_bytes(),
            charges: [c1, c2, c3],
            flags: placement.flags,
        };
        let slots: Vec<usize> = placement.slots.iter().map(|&s| s as usize).collect();
        let (equip, two_handed) = (placement.equip, placement.two_handed);
        let doc = self.cre(handle)?;
        let index = if replace {
            doc.replace_item(&item, &slots, equip, two_handed)
        } else {
            doc.add_item(&item, &slots, equip, two_handed)
        }
        .map_err(|d| diagnostic_error(&d))?;
        u32::try_from(index).map_err(|_| fail("item index does not fit a u32"))
    }

    /// Removes an area's item (container items only, as WeiDU's `DELETE_AREA_ITEM` selects) or a store's item for
    /// sale.
    #[napi(catch_unwind)]
    pub fn remove_item(&mut self, handle: i64, index: u32) -> Result<()> {
        let index = index as usize;
        match &mut self.slot_mut(handle)?.doc {
            Doc::Are(doc) => doc.remove_item(index),
            Doc::Sto(doc) => doc.remove_item(index),
            Doc::Itm(_) | Doc::Cre(_) => return Err(fail("only an area or a store removes items this way")),
        }
        .map_err(|d| diagnostic_error(&d))
    }

    /// An area container's range of the item table, as [first, count].
    #[napi(catch_unwind)]
    pub fn container_items(&mut self, handle: i64, container: u32) -> Result<Vec<u32>> {
        let Doc::Are(doc) = &self.slot(handle)?.doc else {
            return Err(fail("the document is not an area"));
        };
        let (first, count) = doc
            .container_items(container as usize)
            .map_err(|d| diagnostic_error(&d))?;
        [first, count]
            .into_iter()
            .map(|n| u32::try_from(n).map_err(|_| fail("an item index does not fit a u32")))
            .collect()
    }

    /// The document's findings: structural errors and the spec's value warnings.
    #[napi(catch_unwind)]
    pub fn validate(&self, handle: i64) -> Result<Vec<Finding>> {
        Ok(self.slot(handle)?.doc.findings().iter().map(Finding::from).collect())
    }

    /// Stages the document if its encoding changed since it was opened; returns whether it did. The target is the
    /// loose override file already there, or the upper-case name WeiDU gives a biffed resource.
    #[napi(catch_unwind)]
    pub fn commit(&mut self, handle: i64) -> Result<bool> {
        let open = self.slot(handle)?;
        let bytes = open.doc.encode()?;
        if bytes == open.baseline {
            return Ok(false);
        }
        let (resref, ty) = (open.resref.clone(), open.ty);
        let target = target_for(&self.game, &resref, ty).map_err(|e| fail(e.to_string()))?;
        self.staging.stage(&resref, ty, target, bytes);
        Ok(true)
    }

    /// Stages a resource's new bytes as they are, for a text pass the host runs (DLG, BCS); the core validates the
    /// formats it has codecs for at placement.
    #[napi(catch_unwind)]
    pub fn stage_bytes(&mut self, resref: String, ext: String, bytes: Buffer) -> Result<()> {
        let ty = type_of(&ext)?;
        let target = target_for(&self.game, &resref, ty).map_err(|e| fail(e.to_string()))?;
        self.staging.stage(&resref, ty, target, bytes.to_vec());
        Ok(())
    }

    /// Appends a string to the install's `dialog.tlk` (or reuses an identical one, as WeiDU's `SAY` does) and
    /// stages the table; returns the strref.
    #[napi(catch_unwind)]
    pub fn tlk_append(&mut self, text: Buffer) -> Result<u32> {
        if self.tlk.is_none() {
            let path = self
                .game
                .tlk_path()
                .ok_or_else(|| fail("the install has no dialog.tlk"))?;
            let bytes = self
                .game
                .fs()
                .read(&self.game.dir().join(&path))
                .map_err(|e| fail(format!("{path}: {e}")))?;
            self.tlk = Some((path, Tlk::parse(bytes).map_err(|e| fail(e.to_string()))?));
        }
        let Some((path, tlk)) = &mut self.tlk else {
            return Err(fail("the string table did not load"));
        };
        let strref = tlk.append(&text).map_err(|e| fail(e.to_string()))?;
        self.staging.stage_file(path.clone(), tlk.bytes().to_vec());
        u32::try_from(strref).map_err(|_| fail("strref does not fit a u32"))
    }

    /// Removes every `chitin.key` entry of a resource, as WeiDU's `DISABLE_FROM_KEY` does, staging the KEY only
    /// when an entry went; returns how many did.
    #[napi(catch_unwind)]
    pub fn key_disable(&mut self, resref: String, ext: String) -> Result<u32> {
        let ty = type_of(&ext)?;
        let key = self.key.get_or_insert_with(|| self.game.key().clone());
        let removed = key.remove(&resref, ty);
        if removed > 0 {
            let bytes = key.encode().map_err(|e| fail(e.to_string()))?;
            self.staging.stage_file(self.game.key_file().to_owned(), bytes);
        }
        u32::try_from(removed).map_err(|_| fail("count does not fit a u32"))
    }

    /// How many resources and files are staged.
    #[napi(catch_unwind)]
    pub fn staged_count(&self) -> u32 {
        u32::try_from(self.staging.len()).unwrap_or(u32::MAX)
    }

    /// A staged resource's bytes, or `null` when it is not staged.
    #[napi(catch_unwind)]
    pub fn staged_bytes(&self, resref: String, ext: String) -> Result<Option<Buffer>> {
        let ty = type_of(&ext)?;
        Ok(self
            .staging
            .iter()
            .find(|(name, staged)| staged.ty == ty && name.eq_ignore_ascii_case(&resref))
            .map(|(_, staged)| Buffer::from(staged.bytes.clone())))
    }

    /// Replaces a staged resource's bytes without any check, for the control that validation refuses a broken
    /// document before placement. Test use only.
    #[napi(catch_unwind)]
    pub fn stage_raw_for_test(&mut self, resref: String, ext: String, bytes: Buffer) -> Result<()> {
        let ty = type_of(&ext)?;
        let staged = self
            .staging
            .get_mut(&resref, ty)
            .ok_or_else(|| fail(format!("{resref}.{ext} is not staged")))?;
        staged.bytes = bytes.to_vec();
        Ok(())
    }

    /// Validates every staged document; any refusal means nothing may be placed.
    #[napi(catch_unwind)]
    pub fn validate_staged(&self) -> Vec<Refusal> {
        self.staging
            .validate_all(&validate_staged)
            .into_iter()
            .map(|r| Refusal {
                resref: r.resref,
                r#type: u32::from(r.ty),
                message: r.message,
            })
            .collect()
    }

    /// Every staged document's findings, structural errors and value warnings, for counts by code. A document
    /// decode refuses has none here; `validateStaged` reports it.
    #[napi(catch_unwind)]
    pub fn staged_findings(&self) -> Vec<Finding> {
        self.staging
            .iter()
            .filter_map(|(resref, staged)| Doc::decode(staged.ty, &staged.bytes, resref).ok())
            .flat_map(|doc| doc.findings().iter().map(Finding::from).collect::<Vec<_>>())
            .collect()
    }

    /// Places every staged write with WeiDU's bookkeeping into `<backupDir>` (relative to the game directory) for
    /// component `component`; `failAfter` stops after that many files, for the rollback test. Returns the count.
    #[napi(catch_unwind)]
    pub fn place(&self, backup_dir: String, component: u32, fail_after: Option<u32>) -> Result<u32> {
        let component = Component {
            backup_dir,
            number: component,
        };
        let placed = place(
            self.game.fs(),
            &self.staging,
            self.game.dir(),
            &component,
            fail_after.map(|n| n as usize),
        )
        .map_err(|e| fail(e.to_string()))?;
        u32::try_from(placed).map_err(|_| fail("placed count does not fit a u32"))
    }

    /// The game directory as opened.
    #[napi(getter, catch_unwind)]
    pub fn game_dir(&self) -> String {
        self.game.dir().to_string_lossy().into_owned()
    }
}
