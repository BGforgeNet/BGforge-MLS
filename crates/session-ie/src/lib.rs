//! One mod's session over an install: the namespace; ITM, CRE, ARE and STO documents behind numeric handles with
//! their field access and structure operations; `dialog.tlk` appends and `chitin.key` removals; staging,
//! validation and placement. The Node-API addon and the script engine's host both drive this, so a mod gets the
//! same core under Node and under the engine.

use std::path::Path;

use archive_ie::{FileSystem, Game, key::Key, resource_type};
use formats_ie::tlk::Tlk;
use formats_ie::{
    are, cre,
    diagnostic::{Diagnostic, Severity},
    itm, sto,
};
use fs_std::StdFs;
use install::{Component, Staging, place, target_for};

/// Every failure, as the message a caller shows.
pub type Result<T> = std::result::Result<T, String>;

/// Handles pack a slot index into the low bits and the slot's generation above them, so a handle kept after
/// `close` does not reach the document that later reuses its slot. 21 bits of index and 32 of generation stay
/// below 2^53, exact as a JavaScript number.
const INDEX_BITS: u32 = 21;
const INDEX_MASK: i64 = (1 << INDEX_BITS) - 1;

const ITM: u16 = 0x03ed;
const CRE: u16 = 0x03f1;
const ARE: u16 = 0x03f2;
const STO: u16 = 0x03f6;

/// The spec exports the core's tables come from, as a generated API names them; a binding refuses an API built
/// from any other.
#[must_use]
pub fn schema_hashes() -> String {
    format!(
        "itm:{},cre:{},are:{},sto:{}",
        itm::SPEC_HASH,
        cre::SPEC_HASH,
        are::SPEC_HASH,
        sto::SPEC_HASH
    )
}

/// A resource type code by extension.
///
/// # Errors
/// An extension the type table does not know.
pub fn type_of(ext: &str) -> Result<u16> {
    resource_type::type_of(ext).ok_or_else(|| format!("unknown resource extension {ext:?}"))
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
pub type Value = formats_ie::record::Value;

impl Doc {
    fn decode(ty: u16, bytes: &[u8], resref: &str) -> Result<Self> {
        let refused = |reason: String| format!("{resref}: {reason}");
        Ok(match ty {
            ITM => Self::Itm(itm::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            CRE => Self::Cre(cre::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            ARE => Self::Are(are::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            STO => Self::Sto(sto::decode(bytes).map_err(|r| refused(r.to_string()))?.0),
            other => return Err(format!("type {other:#x} has no document in the core")),
        })
    }

    /// The bytes a commit would write: an ITM's patched bytes, a CRE in the canonical layout, an ARE or STO as
    /// edited in place.
    fn encode(&self) -> Result<Vec<u8>> {
        match self {
            Self::Itm(doc) => Ok(doc.bytes().to_vec()),
            Self::Cre(doc) => doc.encode().map_err(|d| d.to_string()),
            Self::Are(doc) => Ok(doc.encode()),
            Self::Sto(doc) => Ok(doc.encode()),
        }
    }

    fn get(&self, record: u32, index: u32, field: &str) -> Result<Value> {
        let index = index as usize;
        let bad = || format!("record kind {record} does not exist in this format");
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
        .map_err(|d| d.to_string())
    }

    fn set(&mut self, record: u32, index: u32, field: &str, value: &Value) -> Result<()> {
        let index = index as usize;
        let bad = || format!("record kind {record} does not exist in this format");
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
        .map_err(|d| d.to_string())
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
                    .ok_or_else(|| format!("record kind {r} has no count"))?,
            ),
            (Self::Are(doc), 1) => doc.container_count(),
            (Self::Are(doc), 2) => doc.item_count(),
            (Self::Sto(doc), 1) => doc.item_count(),
            _ => return Err(format!("record kind {record} has no count in this format")),
        };
        let count = count.ok_or("the section lies outside the file")?;
        u32::try_from(count).map_err(|_| format!("{count} records do not fit a u32"))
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

/// A finding as a runner prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPlacement {
    /// The item's resref.
    pub resref: String,
    /// The three charge counts.
    pub charges: [i64; 3],
    /// The item flags.
    pub flags: i64,
    /// Candidate slots; the first empty one is taken, or the first after its item moves to the inventory.
    pub slots: Vec<usize>,
    /// Into a weapon slot, make it the selected weapon.
    pub equip: bool,
    /// With `equip`, move the shield to the inventory first.
    pub two_handed: bool,
}

/// A staged document the validator refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The resource.
    pub resref: String,
    /// Its type.
    pub ty: u16,
    /// The first error.
    pub message: String,
}

/// The structural check placement runs over every staged document of a type the core reads: decode, then the
/// document's own validation; the first error refuses it. Types the core has no codec for pass.
fn validate_staged(ty: u16, bytes: &[u8]) -> Result<()> {
    if !matches!(ty, ITM | CRE | ARE | STO) {
        return Ok(());
    }
    let doc = Doc::decode(ty, bytes, "staged document")?;
    match doc.findings().into_iter().find(|d| d.severity == Severity::Error) {
        Some(error) => Err(error.to_string()),
        None => Ok(()),
    }
}

/// A CRE's canonical encoding: decoded, then encoded in the core's layout.
///
/// # Errors
/// What the decoder or encoder refuses.
pub fn cre_canonical(bytes: &[u8]) -> Result<Vec<u8>> {
    Doc::decode(CRE, bytes, "creature")?.encode()
}

/// One open install, its open documents, the edited string table and KEY, and the component's staged writes.
#[derive(Debug)]
pub struct Session {
    game: Game<StdFs>,
    slots: Vec<Slot>,
    free: Vec<usize>,
    tlk: Option<(String, Tlk)>,
    key: Option<Key>,
    staging: Staging,
}

impl Session {
    /// Opens an install (`chitin.key`, its BIFs and `override`).
    ///
    /// # Errors
    /// What the archive layer refuses.
    pub fn open(game_dir: &Path) -> Result<Self> {
        let game = Game::open(StdFs, game_dir).map_err(|e| e.to_string())?;
        Ok(Self {
            game,
            slots: Vec::new(),
            free: Vec::new(),
            tlk: None,
            key: None,
            staging: Staging::default(),
        })
    }

    /// The game directory as opened.
    #[must_use]
    pub fn game_dir(&self) -> &Path {
        self.game.dir()
    }

    /// The readable resources of a type, by resref, sorted.
    ///
    /// # Errors
    /// An unknown extension.
    pub fn list(&self, ext: &str) -> Result<Vec<String>> {
        let ty = type_of(ext)?;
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
    ///
    /// # Errors
    /// An unknown extension.
    pub fn exists(&self, resref: &str, ext: &str) -> Result<bool> {
        Ok(self.game.can_read(resref, type_of(ext)?))
    }

    /// A resource's winning bytes: the staged ones once the mod staged it, as a WeiDU component's later
    /// `COPY_EXISTING` reads what an earlier one wrote to `override`.
    ///
    /// # Errors
    /// An unknown extension or an unreadable resource.
    pub fn read(&self, resref: &str, ext: &str) -> Result<Vec<u8>> {
        self.current(resref, type_of(ext)?)
    }

    fn current(&self, resref: &str, ty: u16) -> Result<Vec<u8>> {
        match self.staging.get(resref, ty) {
            Some(staged) => Ok(staged.bytes.clone()),
            None => self.game.read(resref, ty).map_err(|e| e.to_string()),
        }
    }

    /// Opens an ITM, CRE, ARE or STO as a document, from its staged bytes when the mod staged it; the handle stays
    /// valid until `close`.
    ///
    /// # Errors
    /// An unreadable resource or one its decoder refuses.
    pub fn open_doc(&mut self, resref: &str, ext: &str) -> Result<i64> {
        let ty = type_of(ext)?;
        let bytes = self.current(resref, ty)?;
        let doc = Doc::decode(ty, &bytes, resref)?;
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
            return Err("too many open documents".to_owned());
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
            .ok_or_else(|| format!("document handle {handle} is closed or was never opened"))
    }

    fn slot_mut(&mut self, handle: i64) -> Result<&mut OpenDoc> {
        let (index, generation) = ((handle & INDEX_MASK) as usize, handle >> INDEX_BITS);
        self.slots
            .get_mut(index)
            .filter(|slot| i64::from(slot.generation) == generation)
            .and_then(|slot| slot.doc.as_mut())
            .ok_or_else(|| format!("document handle {handle} is closed or was never opened"))
    }

    /// Closes a document; its handle is dead from here on, whatever later reuses the slot.
    ///
    /// # Errors
    /// A dead handle.
    pub fn close(&mut self, handle: i64) -> Result<()> {
        self.slot(handle)?;
        let index = (handle & INDEX_MASK) as usize;
        let slot = &mut self.slots[index];
        slot.doc = None;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(index);
        Ok(())
    }

    /// A field's value.
    ///
    /// # Errors
    /// A dead handle, an unknown record kind or field, or an unreadable record.
    pub fn get(&self, handle: i64, record: u32, index: u32, field: &str) -> Result<Value> {
        self.slot(handle)?.doc.get(record, index, field)
    }

    /// An integer field.
    ///
    /// # Errors
    /// As [`Session::get`], or a field that is not an integer.
    pub fn get_int(&self, handle: i64, record: u32, index: u32, field: &str) -> Result<i64> {
        match self.get(handle, record, index, field)? {
            Value::Int(v) => Ok(v),
            other @ (Value::Chars(_) | Value::Ints(_)) => Err(format!("{field} is not an integer field: {other:?}")),
        }
    }

    /// A string field, up to its first NUL; bytes outside ASCII come back as Latin-1 characters.
    ///
    /// # Errors
    /// As [`Session::get`], or a field that is not a string.
    pub fn get_text(&self, handle: i64, record: u32, index: u32, field: &str) -> Result<String> {
        match self.get(handle, record, index, field)? {
            Value::Chars(bytes) => Ok(bytes.iter().map(|&b| char::from(b)).collect()),
            other @ (Value::Int(_) | Value::Ints(_)) => Err(format!("{field} is not a string field: {other:?}")),
        }
    }

    /// An array field's elements.
    ///
    /// # Errors
    /// As [`Session::get`], or a field that is not an array.
    pub fn get_ints(&self, handle: i64, record: u32, index: u32, field: &str) -> Result<Vec<i64>> {
        match self.get(handle, record, index, field)? {
            Value::Ints(values) => Ok(values),
            other @ (Value::Int(_) | Value::Chars(_)) => Err(format!("{field} is not an array field: {other:?}")),
        }
    }

    /// Sets a field; a value outside the field's range or form is refused.
    ///
    /// # Errors
    /// A dead handle, an unknown field, or a refused value.
    pub fn set(&mut self, handle: i64, record: u32, index: u32, field: &str, value: &Value) -> Result<()> {
        self.slot_mut(handle)?.doc.set(record, index, field, value)
    }

    /// How many records of a kind the document holds; an unreadable section is an error.
    ///
    /// # Errors
    /// A dead handle, a kind with no count, or an unreadable section.
    pub fn count(&self, handle: i64, record: u32) -> Result<u32> {
        self.slot(handle)?.doc.count(record)
    }

    fn itm(&mut self, handle: i64) -> Result<&mut itm::Doc> {
        match &mut self.slot_mut(handle)?.doc {
            Doc::Itm(doc) => Ok(doc),
            Doc::Cre(_) | Doc::Are(_) | Doc::Sto(_) => Err("the document is not an ITM".to_owned()),
        }
    }

    fn cre(&mut self, handle: i64) -> Result<&mut cre::Doc> {
        match &mut self.slot_mut(handle)?.doc {
            Doc::Cre(doc) => Ok(doc),
            Doc::Itm(_) | Doc::Are(_) | Doc::Sto(_) => Err("the document is not a CRE".to_owned()),
        }
    }

    /// Removes an ITM ability and the effects it owns.
    ///
    /// # Errors
    /// Not an ITM, or the operation refused.
    pub fn remove_ability(&mut self, handle: i64, index: usize) -> Result<()> {
        self.itm(handle)?.remove_ability(index).map_err(|d| d.to_string())
    }

    /// Removes an ITM effect from the flat list and from its owner's range.
    ///
    /// # Errors
    /// Not an ITM, or the operation refused.
    pub fn remove_effect(&mut self, handle: i64, index: usize) -> Result<()> {
        self.itm(handle)?.remove_effect(index).map_err(|d| d.to_string())
    }

    /// Adds a zeroed ITM effect at the end of an owner's range (`ability` absent: the equipping effects); returns
    /// its index in the flat list.
    ///
    /// # Errors
    /// Not an ITM, or the operation refused.
    pub fn add_effect(&mut self, handle: i64, ability: Option<usize>) -> Result<usize> {
        let owner = ability.map_or(itm::Owner::Equipping, itm::Owner::Ability);
        self.itm(handle)?.add_effect(owner).map_err(|d| d.to_string())
    }

    /// A creature's item slot: an item-table index, -1 for empty, or for the last two the selected weapon and its
    /// ability.
    ///
    /// # Errors
    /// Not a CRE, or a slot out of range.
    pub fn cre_slot(&mut self, handle: i64, slot: usize) -> Result<i64> {
        self.cre(handle)?.slot(slot).map_err(|d| d.to_string())
    }

    /// Sets a creature's item slot.
    ///
    /// # Errors
    /// Not a CRE, or a slot or value out of range.
    pub fn cre_set_slot(&mut self, handle: i64, slot: usize, value: i64) -> Result<()> {
        self.cre(handle)?.set_slot(slot, value).map_err(|d| d.to_string())
    }

    /// Removes a creature's item and relinks its slots.
    ///
    /// # Errors
    /// Not a CRE, or the operation refused.
    pub fn cre_remove_item(&mut self, handle: i64, index: usize) -> Result<()> {
        self.cre(handle)?.remove_item(index).map_err(|d| d.to_string())
    }

    /// Adds an item as WeiDU's `ADD_CRE_ITEM` does (`replace` false), or replaces the item in the first occupied
    /// slot of the placement as `REPLACE_CRE_ITEM` does, adding it when none holds one; returns its index in the
    /// item table.
    ///
    /// # Errors
    /// Not a CRE, or the operation refused.
    pub fn cre_put_item(&mut self, handle: i64, placement: &ItemPlacement, replace: bool) -> Result<usize> {
        let item = cre::NewItem {
            resref: placement.resref.as_bytes(),
            charges: placement.charges,
            flags: placement.flags,
        };
        let (equip, two_handed) = (placement.equip, placement.two_handed);
        let doc = self.cre(handle)?;
        if replace {
            doc.replace_item(&item, &placement.slots, equip, two_handed)
        } else {
            doc.add_item(&item, &placement.slots, equip, two_handed)
        }
        .map_err(|d| d.to_string())
    }

    /// Removes an area's item (container items only, as WeiDU's `DELETE_AREA_ITEM` selects) or a store's item for
    /// sale.
    ///
    /// # Errors
    /// Not an area or store, or the operation refused.
    pub fn remove_item(&mut self, handle: i64, index: usize) -> Result<()> {
        match &mut self.slot_mut(handle)?.doc {
            Doc::Are(doc) => doc.remove_item(index),
            Doc::Sto(doc) => doc.remove_item(index),
            Doc::Itm(_) | Doc::Cre(_) => return Err("only an area or a store removes items this way".to_owned()),
        }
        .map_err(|d| d.to_string())
    }

    /// An area container's range of the item table, as (first, count).
    ///
    /// # Errors
    /// Not an area, or the container refused.
    pub fn container_items(&self, handle: i64, container: usize) -> Result<(usize, usize)> {
        let Doc::Are(doc) = &self.slot(handle)?.doc else {
            return Err("the document is not an area".to_owned());
        };
        doc.container_items(container).map_err(|d| d.to_string())
    }

    /// The document's findings: structural errors and the spec's value warnings.
    ///
    /// # Errors
    /// A dead handle.
    pub fn validate(&self, handle: i64) -> Result<Vec<Finding>> {
        Ok(self.slot(handle)?.doc.findings().iter().map(Finding::from).collect())
    }

    /// Stages the document if its encoding changed since it was opened; returns whether it did. The target is the
    /// loose override file already there, or the upper-case name WeiDU gives a biffed resource.
    ///
    /// # Errors
    /// A dead handle, or an encoding or target the core refuses.
    pub fn commit(&mut self, handle: i64) -> Result<bool> {
        let open = self.slot(handle)?;
        let bytes = open.doc.encode()?;
        if bytes == open.baseline {
            return Ok(false);
        }
        let (resref, ty) = (open.resref.clone(), open.ty);
        let target = target_for(&self.game, &resref, ty).map_err(|e| e.to_string())?;
        self.staging.stage(&resref, ty, target, bytes);
        Ok(true)
    }

    /// Stages a resource's new bytes as they are, for a text pass the host runs (DLG, BCS); the core validates the
    /// formats it has codecs for at placement.
    ///
    /// # Errors
    /// An unknown extension or a target the core refuses.
    pub fn stage_bytes(&mut self, resref: &str, ext: &str, bytes: Vec<u8>) -> Result<()> {
        let ty = type_of(ext)?;
        let target = target_for(&self.game, resref, ty).map_err(|e| e.to_string())?;
        self.staging.stage(resref, ty, target, bytes);
        Ok(())
    }

    /// Appends a string to the install's `dialog.tlk` (or reuses an identical one, as WeiDU's `SAY` does) and
    /// stages the table; returns the strref.
    ///
    /// # Errors
    /// No string table, or one the reader refuses.
    pub fn tlk_append(&mut self, text: &[u8]) -> Result<u32> {
        if self.tlk.is_none() {
            let path = self.game.tlk_path().ok_or("the install has no dialog.tlk")?;
            let bytes = self
                .game
                .fs()
                .read(&self.game.dir().join(&path))
                .map_err(|e| format!("{path}: {e}"))?;
            self.tlk = Some((path, Tlk::parse(bytes).map_err(|e| e.to_string())?));
        }
        let Some((path, tlk)) = &mut self.tlk else {
            return Err("the string table did not load".to_owned());
        };
        let strref = tlk.append(text).map_err(|e| e.to_string())?;
        self.staging.stage_file(path.clone(), tlk.bytes().to_vec());
        u32::try_from(strref).map_err(|_| "strref does not fit a u32".to_owned())
    }

    /// Removes every `chitin.key` entry of a resource, as WeiDU's `DISABLE_FROM_KEY` does, staging the KEY only
    /// when an entry went; returns how many did.
    ///
    /// # Errors
    /// An unknown extension, or a KEY the encoder refuses.
    pub fn key_disable(&mut self, resref: &str, ext: &str) -> Result<usize> {
        let ty = type_of(ext)?;
        let key = self.key.get_or_insert_with(|| self.game.key().clone());
        let removed = key.remove(resref, ty);
        if removed > 0 {
            let bytes = key.encode().map_err(|e| e.to_string())?;
            self.staging.stage_file(self.game.key_file().to_owned(), bytes);
        }
        Ok(removed)
    }

    /// How many resources and files are staged.
    #[must_use]
    pub fn staged_count(&self) -> usize {
        self.staging.len()
    }

    /// A staged resource's bytes, or `None` when it is not staged.
    ///
    /// # Errors
    /// An unknown extension.
    pub fn staged_bytes(&self, resref: &str, ext: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.staging.get(resref, type_of(ext)?).map(|s| s.bytes.clone()))
    }

    /// Replaces a staged resource's bytes without any check, for the control that validation refuses a broken
    /// document before placement. Test use only.
    ///
    /// # Errors
    /// The resource is not staged.
    pub fn stage_raw_for_test(&mut self, resref: &str, ext: &str, bytes: Vec<u8>) -> Result<()> {
        let ty = type_of(ext)?;
        let staged = self
            .staging
            .get_mut(resref, ty)
            .ok_or_else(|| format!("{resref}.{ext} is not staged"))?;
        staged.bytes = bytes;
        Ok(())
    }

    /// Validates every staged document; any refusal means nothing may be placed.
    #[must_use]
    pub fn validate_staged(&self) -> Vec<Refusal> {
        self.staging
            .validate_all(&validate_staged)
            .into_iter()
            .map(|r| Refusal {
                resref: r.resref,
                ty: r.ty,
                message: r.message,
            })
            .collect()
    }

    /// Every staged document's findings, structural errors and value warnings, for counts by code. A document
    /// decode refuses has none here; `validate_staged` reports it.
    #[must_use]
    pub fn staged_findings(&self) -> Vec<Finding> {
        self.staging
            .iter()
            .filter_map(|(resref, staged)| Doc::decode(staged.ty, &staged.bytes, resref).ok())
            .flat_map(|doc| doc.findings().iter().map(Finding::from).collect::<Vec<_>>())
            .collect()
    }

    /// Places every staged write with WeiDU's bookkeeping into `backup_dir` (relative to the game directory) for
    /// component `component`; `fail_after` stops after that many files, for the rollback test. Returns the count.
    ///
    /// # Errors
    /// What placement refuses, or the simulated failure.
    pub fn place(&self, backup_dir: &str, component: u32, fail_after: Option<usize>) -> Result<usize> {
        let component = Component {
            backup_dir: backup_dir.to_owned(),
            number: component,
        };
        place(self.game.fs(), &self.staging, self.game.dir(), &component, fail_after).map_err(|e| e.to_string())
    }
}
