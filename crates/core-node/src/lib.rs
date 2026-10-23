//! Node-API binding of the core for mod scripts run under Node: an install's namespace, ITM documents behind numeric
//! handles, staging, validation and placement. Every export catches a panic and throws it as a JavaScript error, so
//! a fault in the core cannot abort the Node process.

use std::path::{Path, PathBuf};

use archive_ie::{Game, resource_type};
use formats_ie::{
    diagnostic::{Diagnostic, Severity},
    itm::{self, Doc, Owner, Place, Value},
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

fn fail(message: impl Into<String>) -> Error {
    Error::from_reason(message.into())
}

fn diagnostic_error(d: &Diagnostic) -> Error {
    fail(d.to_string())
}

#[derive(Debug)]
struct OpenDoc {
    resref: String,
    original: Vec<u8>,
    doc: Doc,
}

#[derive(Debug)]
struct Slot {
    generation: u32,
    doc: Option<OpenDoc>,
}

/// One open install, its open documents and the component's staged writes.
#[napi]
#[derive(Debug)]
pub struct Core {
    game: Game<StdFs>,
    slots: Vec<Slot>,
    free: Vec<usize>,
    staging: Staging,
}

/// A record of an ITM: 0 the header, 1 an ability, 2 an effect of the flat list.
fn place_of(record: u32, index: u32) -> Result<Place> {
    let index = index as usize;
    match record {
        0 => Ok(Place::Header),
        1 => Ok(Place::Ability(index)),
        2 => Ok(Place::Effect(index)),
        other => Err(fail(format!(
            "record kind {other} is not 0 (header), 1 (ability) or 2 (effect)"
        ))),
    }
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

/// The structural check placement runs over every staged document of a type the core reads.
fn validate_staged(ty: u16, bytes: &[u8]) -> std::result::Result<(), String> {
    if ty != ITM {
        return Ok(());
    }
    let (doc, decode_findings) = itm::decode(bytes).map_err(|refused| refused.to_string())?;
    let validate_findings = doc.validate();
    match decode_findings
        .iter()
        .chain(&validate_findings)
        .find(|d| d.severity == Severity::Error)
    {
        Some(error) => Err(error.to_string()),
        None => Ok(()),
    }
}

/// The export hash the core's ITM tables were generated from; the generated TypeScript API checks it at bind time.
#[napi(catch_unwind)]
pub fn schema_hash() -> String {
    itm::SPEC_HASH.to_owned()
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
    /// spec export the core's tables were built from.
    #[napi(factory, catch_unwind)]
    pub fn open(game_dir: String, schema_hash: String) -> Result<Self> {
        if schema_hash != itm::SPEC_HASH {
            return Err(fail(format!(
                "the TypeScript API was generated from spec export {schema_hash}, the addon's tables from {}: \
                 run `pnpm spec-export` and `pnpm core-node:build`",
                itm::SPEC_HASH
            )));
        }
        let game = Game::open(StdFs, Path::new(&game_dir)).map_err(|e| fail(e.to_string()))?;
        Ok(Self {
            game,
            slots: Vec::new(),
            free: Vec::new(),
            staging: Staging::default(),
        })
    }

    /// The readable resources of a type, by resref, sorted.
    #[napi(catch_unwind)]
    pub fn list(&self, ext: String) -> Result<Vec<String>> {
        let ty = resource_type::type_of(&ext).ok_or_else(|| fail(format!("unknown resource extension {ext:?}")))?;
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

    /// A resource's winning bytes.
    #[napi(catch_unwind)]
    pub fn read(&self, resref: String, ext: String) -> Result<Buffer> {
        let ty = resource_type::type_of(&ext).ok_or_else(|| fail(format!("unknown resource extension {ext:?}")))?;
        self.game
            .read(&resref, ty)
            .map(Buffer::from)
            .map_err(|e| fail(e.to_string()))
    }

    /// Opens an ITM as a document; the handle stays valid until `close`.
    #[napi(catch_unwind)]
    pub fn open_itm(&mut self, resref: String) -> Result<i64> {
        let original = self.game.read(&resref, ITM).map_err(|e| fail(e.to_string()))?;
        let (doc, _) = itm::decode(&original).map_err(|refused| fail(format!("{resref}: {refused}")))?;
        let open = OpenDoc {
            resref: resref.to_uppercase(),
            original,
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
        match self.slot(handle)?.doc.get(place_of(record, index)?, &field) {
            Ok(Value::Int(v)) => Ok(v),
            Ok(other) => Err(fail(format!("{field} is not an integer field: {other:?}"))),
            Err(d) => Err(diagnostic_error(&d)),
        }
    }

    /// A string field, up to its first NUL; bytes outside ASCII come back as Latin-1 characters.
    #[napi(catch_unwind)]
    pub fn get_text(&self, handle: i64, record: u32, index: u32, field: String) -> Result<String> {
        match self.slot(handle)?.doc.get(place_of(record, index)?, &field) {
            Ok(Value::Chars(bytes)) => Ok(bytes.iter().map(|&b| char::from(b)).collect()),
            Ok(other) => Err(fail(format!("{field} is not a string field: {other:?}"))),
            Err(d) => Err(diagnostic_error(&d)),
        }
    }

    /// An array field's elements.
    #[napi(catch_unwind)]
    pub fn get_ints(&self, handle: i64, record: u32, index: u32, field: String) -> Result<Vec<i64>> {
        match self.slot(handle)?.doc.get(place_of(record, index)?, &field) {
            Ok(Value::Ints(values)) => Ok(values),
            Ok(other) => Err(fail(format!("{field} is not an array field: {other:?}"))),
            Err(d) => Err(diagnostic_error(&d)),
        }
    }

    fn set(&mut self, handle: i64, record: u32, index: u32, field: &str, value: &Value) -> Result<()> {
        let place = place_of(record, index)?;
        self.slot_mut(handle)?
            .doc
            .set(place, field, value)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Sets an integer field; a value outside the field's range is refused.
    #[napi(catch_unwind)]
    pub fn set_int(&mut self, handle: i64, record: u32, index: u32, field: String, value: i64) -> Result<()> {
        self.set(handle, record, index, &field, &Value::Int(value))
    }

    /// Sets a string field; only printable ASCII without spaces, up to the field's width, is accepted.
    #[napi(catch_unwind)]
    pub fn set_text(&mut self, handle: i64, record: u32, index: u32, field: String, value: String) -> Result<()> {
        self.set(handle, record, index, &field, &Value::Chars(value.into_bytes()))
    }

    /// Sets an array field's elements.
    #[napi(catch_unwind)]
    pub fn set_ints(&mut self, handle: i64, record: u32, index: u32, field: String, value: Vec<i64>) -> Result<()> {
        self.set(handle, record, index, &field, &Value::Ints(value))
    }

    /// The number of abilities (`record` 1) or effects (2); an unreadable section throws.
    #[napi(catch_unwind)]
    pub fn count(&self, handle: i64, record: u32) -> Result<u32> {
        let doc = &self.slot(handle)?.doc;
        let state = match record {
            1 => doc.abilities(),
            2 => doc.effects(),
            other => return Err(fail(format!("record kind {other} has no count"))),
        };
        match state {
            itm::SectionState::Readable { count, .. } => {
                u32::try_from(count).map_err(|_| fail(format!("{count} records do not fit a u32")))
            }
            itm::SectionState::Unreadable => Err(fail("the section lies outside the file")),
        }
    }

    /// Removes an ability and the effects it owns.
    #[napi(catch_unwind)]
    pub fn remove_ability(&mut self, handle: i64, index: u32) -> Result<()> {
        self.slot_mut(handle)?
            .doc
            .remove_ability(index as usize)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Removes an effect from the flat list and from its owner's range.
    #[napi(catch_unwind)]
    pub fn remove_effect(&mut self, handle: i64, index: u32) -> Result<()> {
        self.slot_mut(handle)?
            .doc
            .remove_effect(index as usize)
            .map_err(|d| diagnostic_error(&d))
    }

    /// Adds a zeroed effect at the end of an owner's range (`ability` absent: the equipping effects); returns its
    /// index in the flat list.
    #[napi(catch_unwind)]
    pub fn add_effect(&mut self, handle: i64, ability: Option<u32>) -> Result<u32> {
        let owner = ability.map_or(Owner::Equipping, |a| Owner::Ability(a as usize));
        let index = self
            .slot_mut(handle)?
            .doc
            .add_effect(owner)
            .map_err(|d| diagnostic_error(&d))?;
        u32::try_from(index).map_err(|_| fail("effect index does not fit a u32"))
    }

    /// The document's findings: structural errors and the spec's value warnings.
    #[napi(catch_unwind)]
    pub fn validate(&self, handle: i64) -> Result<Vec<Finding>> {
        Ok(self.slot(handle)?.doc.validate().iter().map(Finding::from).collect())
    }

    /// Stages the document if its bytes changed since it was opened; returns whether it did. The target is the
    /// loose override file already there, or the upper-case name WeiDU gives a biffed resource.
    #[napi(catch_unwind)]
    pub fn commit(&mut self, handle: i64) -> Result<bool> {
        let open = self.slot(handle)?;
        if open.doc.bytes() == open.original.as_slice() {
            return Ok(false);
        }
        let target = target_for(&self.game, &open.resref, ITM).map_err(|e| fail(e.to_string()))?;
        let (resref, bytes) = (open.resref.clone(), open.doc.bytes().to_vec());
        self.staging.stage(&resref, ITM, target, bytes);
        Ok(true)
    }

    /// How many resources are staged.
    #[napi(catch_unwind)]
    pub fn staged_count(&self) -> u32 {
        u32::try_from(self.staging.len()).unwrap_or(u32::MAX)
    }

    /// A staged resource's bytes, or `null` when it is not staged.
    #[napi(catch_unwind)]
    pub fn staged_bytes(&self, resref: String, ext: String) -> Result<Option<Buffer>> {
        let ty = resource_type::type_of(&ext).ok_or_else(|| fail(format!("unknown resource extension {ext:?}")))?;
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
        let ty = resource_type::type_of(&ext).ok_or_else(|| fail(format!("unknown resource extension {ext:?}")))?;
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

    /// Every staged ITM's findings, structural errors and value warnings, for counts by code. A document decode
    /// refuses has none here; `validateStaged` reports it.
    #[napi(catch_unwind)]
    pub fn staged_findings(&self) -> Vec<Finding> {
        self.staging
            .iter()
            .filter(|(_, staged)| staged.ty == ITM)
            .filter_map(|(_, staged)| itm::decode(&staged.bytes).ok())
            .flat_map(|(doc, _)| doc.validate().iter().map(Finding::from).collect::<Vec<_>>())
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
        PathBuf::from(self.game.dir()).to_string_lossy().into_owned()
    }
}
