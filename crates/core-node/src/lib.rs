//! Node-API binding of the core for mod scripts run under Node: the `session-ie` session (an install's namespace,
//! documents behind numeric handles, `dialog.tlk` appends and `chitin.key` removals, staging, validation and
//! placement) behind JavaScript-shaped arguments. Every export catches a panic and throws it as a JavaScript error,
//! so a fault in the core cannot abort the Node process.

use std::path::Path;

use napi::bindgen_prelude::{Buffer, Error, Result};
use napi_derive::napi;
use session_ie::{Session, Value, schema_hashes};

fn fail(message: impl Into<String>) -> Error {
    Error::from_reason(message.into())
}

/// The session's failures as JavaScript errors.
trait OrThrow<T> {
    fn or_throw(self) -> Result<T>;
}

impl<T> OrThrow<T> for session_ie::Result<T> {
    fn or_throw(self) -> Result<T> {
        self.map_err(fail)
    }
}

fn to_u32(n: usize, what: &str) -> Result<u32> {
    u32::try_from(n).map_err(|_| fail(format!("{what} does not fit a u32")))
}

/// One open install, its open documents, the edited string table and KEY, and the component's staged writes.
#[napi]
#[derive(Debug)]
pub struct Core {
    session: Session,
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

impl From<session_ie::Finding> for Finding {
    fn from(f: session_ie::Finding) -> Self {
        Self {
            severity: f.severity,
            code: f.code,
            path: f.path,
            message: f.message,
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

/// The export hashes the core's tables were generated from; the generated TypeScript API checks them at bind time.
#[napi(catch_unwind)]
pub fn schema_hash() -> String {
    schema_hashes()
}

/// A CRE's canonical encoding (decoded, then encoded in the core's layout), so two files that decode to the same
/// document compare equal; the install comparer's reader for creatures the TypeScript parser refuses.
#[napi(catch_unwind)]
pub fn cre_canonical(bytes: Buffer) -> Result<Buffer> {
    session_ie::cre_canonical(&bytes).or_throw().map(Buffer::from)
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
        Ok(Self {
            session: Session::open(Path::new(&game_dir)).or_throw()?,
        })
    }

    /// The readable resources of a type, by resref, sorted.
    #[napi(catch_unwind)]
    pub fn list(&self, ext: String) -> Result<Vec<String>> {
        self.session.list(&ext).or_throw()
    }

    /// Whether a resource can be read, as WeiDU's `FILE_EXISTS_IN_GAME` answers.
    #[napi(catch_unwind)]
    pub fn exists(&self, resref: String, ext: String) -> Result<bool> {
        self.session.exists(&resref, &ext).or_throw()
    }

    /// A resource's winning bytes: the staged ones once the mod staged it, as a WeiDU component's later
    /// `COPY_EXISTING` reads what an earlier one wrote to `override`.
    #[napi(catch_unwind)]
    pub fn read(&self, resref: String, ext: String) -> Result<Buffer> {
        self.session.read(&resref, &ext).or_throw().map(Buffer::from)
    }

    /// Opens an ITM, CRE, ARE or STO as a document, from its staged bytes when the mod staged it; the handle stays
    /// valid until `close`.
    #[napi(catch_unwind)]
    pub fn open_doc(&mut self, resref: String, ext: String) -> Result<i64> {
        self.session.open_doc(&resref, &ext).or_throw()
    }

    /// Closes a document; its handle is dead from here on, whatever later reuses the slot.
    #[napi(catch_unwind)]
    pub fn close(&mut self, handle: i64) -> Result<()> {
        self.session.close(handle).or_throw()
    }

    /// An integer field.
    #[napi(catch_unwind)]
    pub fn get_int(&self, handle: i64, record: u32, index: u32, field: String) -> Result<i64> {
        self.session.get_int(handle, record, index, &field).or_throw()
    }

    /// A string field, up to its first NUL; bytes outside ASCII come back as Latin-1 characters.
    #[napi(catch_unwind)]
    pub fn get_text(&self, handle: i64, record: u32, index: u32, field: String) -> Result<String> {
        self.session.get_text(handle, record, index, &field).or_throw()
    }

    /// An array field's elements.
    #[napi(catch_unwind)]
    pub fn get_ints(&self, handle: i64, record: u32, index: u32, field: String) -> Result<Vec<i64>> {
        self.session.get_ints(handle, record, index, &field).or_throw()
    }

    /// Sets an integer field; a value outside the field's range is refused.
    #[napi(catch_unwind)]
    pub fn set_int(&mut self, handle: i64, record: u32, index: u32, field: String, value: i64) -> Result<()> {
        self.session
            .set(handle, record, index, &field, &Value::Int(value))
            .or_throw()
    }

    /// Sets a string field; only printable ASCII without spaces, up to the field's width, is accepted.
    #[napi(catch_unwind)]
    pub fn set_text(&mut self, handle: i64, record: u32, index: u32, field: String, value: String) -> Result<()> {
        self.session
            .set(handle, record, index, &field, &Value::Chars(value.into_bytes()))
            .or_throw()
    }

    /// Sets an array field's elements.
    #[napi(catch_unwind)]
    pub fn set_ints(&mut self, handle: i64, record: u32, index: u32, field: String, value: Vec<i64>) -> Result<()> {
        self.session
            .set(handle, record, index, &field, &Value::Ints(value))
            .or_throw()
    }

    /// How many records of a kind the document holds; an unreadable section throws.
    #[napi(catch_unwind)]
    pub fn count(&self, handle: i64, record: u32) -> Result<u32> {
        self.session.count(handle, record).or_throw()
    }

    /// Removes an ITM ability and the effects it owns.
    #[napi(catch_unwind)]
    pub fn remove_ability(&mut self, handle: i64, index: u32) -> Result<()> {
        self.session.remove_ability(handle, index as usize).or_throw()
    }

    /// Removes an ITM effect from the flat list and from its owner's range.
    #[napi(catch_unwind)]
    pub fn remove_effect(&mut self, handle: i64, index: u32) -> Result<()> {
        self.session.remove_effect(handle, index as usize).or_throw()
    }

    /// Adds a zeroed ITM effect at the end of an owner's range (`ability` absent: the equipping effects); returns
    /// its index in the flat list.
    #[napi(catch_unwind)]
    pub fn add_effect(&mut self, handle: i64, ability: Option<u32>) -> Result<u32> {
        let index = self
            .session
            .add_effect(handle, ability.map(|a| a as usize))
            .or_throw()?;
        to_u32(index, "effect index")
    }

    /// A creature's item slot: an item-table index, -1 for empty, or for the last two the selected weapon and its
    /// ability.
    #[napi(catch_unwind)]
    pub fn cre_slot(&mut self, handle: i64, slot: u32) -> Result<i64> {
        self.session.cre_slot(handle, slot as usize).or_throw()
    }

    /// Sets a creature's item slot.
    #[napi(catch_unwind)]
    pub fn cre_set_slot(&mut self, handle: i64, slot: u32, value: i64) -> Result<()> {
        self.session.cre_set_slot(handle, slot as usize, value).or_throw()
    }

    /// Removes a creature's item and relinks its slots.
    #[napi(catch_unwind)]
    pub fn cre_remove_item(&mut self, handle: i64, index: u32) -> Result<()> {
        self.session.cre_remove_item(handle, index as usize).or_throw()
    }

    /// Adds an item as WeiDU's `ADD_CRE_ITEM` does; returns its index in the item table.
    #[napi(catch_unwind)]
    pub fn cre_add_item(&mut self, handle: i64, placement: ItemPlacement) -> Result<u32> {
        self.put_item(handle, placement, false)
    }

    /// Replaces the item in the first occupied slot of the placement as WeiDU's `REPLACE_CRE_ITEM` does, or adds it
    /// when none holds one; returns its index in the item table.
    #[napi(catch_unwind)]
    pub fn cre_replace_item(&mut self, handle: i64, placement: ItemPlacement) -> Result<u32> {
        self.put_item(handle, placement, true)
    }

    fn put_item(&mut self, handle: i64, placement: ItemPlacement, replace: bool) -> Result<u32> {
        let [c1, c2, c3] = placement.charges[..] else {
            return Err(fail("an item takes exactly three charge counts"));
        };
        let placement = session_ie::ItemPlacement {
            resref: placement.resref,
            charges: [c1, c2, c3],
            flags: placement.flags,
            slots: placement.slots.iter().map(|&s| s as usize).collect(),
            equip: placement.equip,
            two_handed: placement.two_handed,
        };
        let index = self.session.cre_put_item(handle, &placement, replace).or_throw()?;
        to_u32(index, "item index")
    }

    /// Removes an area's item (container items only, as WeiDU's `DELETE_AREA_ITEM` selects) or a store's item for
    /// sale.
    #[napi(catch_unwind)]
    pub fn remove_item(&mut self, handle: i64, index: u32) -> Result<()> {
        self.session.remove_item(handle, index as usize).or_throw()
    }

    /// An area container's range of the item table, as [first, count].
    #[napi(catch_unwind)]
    pub fn container_items(&mut self, handle: i64, container: u32) -> Result<Vec<u32>> {
        let (first, count) = self.session.container_items(handle, container as usize).or_throw()?;
        Ok(vec![to_u32(first, "an item index")?, to_u32(count, "an item count")?])
    }

    /// The document's findings: structural errors and the spec's value warnings.
    #[napi(catch_unwind)]
    pub fn validate(&self, handle: i64) -> Result<Vec<Finding>> {
        Ok(self
            .session
            .validate(handle)
            .or_throw()?
            .into_iter()
            .map(Finding::from)
            .collect())
    }

    /// Stages the document if its encoding changed since it was opened; returns whether it did. The target is the
    /// loose override file already there, or the upper-case name WeiDU gives a biffed resource.
    #[napi(catch_unwind)]
    pub fn commit(&mut self, handle: i64) -> Result<bool> {
        self.session.commit(handle).or_throw()
    }

    /// Stages a resource's new bytes as they are, for a text pass the host runs (DLG, BCS); the core validates the
    /// formats it has codecs for at placement.
    #[napi(catch_unwind)]
    pub fn stage_bytes(&mut self, resref: String, ext: String, bytes: Buffer) -> Result<()> {
        self.session.stage_bytes(&resref, &ext, bytes.to_vec()).or_throw()
    }

    /// Appends a string to the install's `dialog.tlk` (or reuses an identical one, as WeiDU's `SAY` does) and
    /// stages the table; returns the strref.
    #[napi(catch_unwind)]
    pub fn tlk_append(&mut self, text: Buffer) -> Result<u32> {
        self.session.tlk_append(&text).or_throw()
    }

    /// Removes every `chitin.key` entry of a resource, as WeiDU's `DISABLE_FROM_KEY` does, staging the KEY only
    /// when an entry went; returns how many did.
    #[napi(catch_unwind)]
    pub fn key_disable(&mut self, resref: String, ext: String) -> Result<u32> {
        let removed = self.session.key_disable(&resref, &ext).or_throw()?;
        to_u32(removed, "count")
    }

    /// How many resources and files are staged.
    #[napi(catch_unwind)]
    pub fn staged_count(&self) -> u32 {
        u32::try_from(self.session.staged_count()).unwrap_or(u32::MAX)
    }

    /// A staged resource's bytes, or `null` when it is not staged.
    #[napi(catch_unwind)]
    pub fn staged_bytes(&self, resref: String, ext: String) -> Result<Option<Buffer>> {
        Ok(self.session.staged_bytes(&resref, &ext).or_throw()?.map(Buffer::from))
    }

    /// Replaces a staged resource's bytes without any check, for the control that validation refuses a broken
    /// document before placement. Test use only.
    #[napi(catch_unwind)]
    pub fn stage_raw_for_test(&mut self, resref: String, ext: String, bytes: Buffer) -> Result<()> {
        self.session
            .stage_raw_for_test(&resref, &ext, bytes.to_vec())
            .or_throw()
    }

    /// Validates every staged document; any refusal means nothing may be placed.
    #[napi(catch_unwind)]
    pub fn validate_staged(&self) -> Vec<Refusal> {
        self.session
            .validate_staged()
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
        self.session.staged_findings().into_iter().map(Finding::from).collect()
    }

    /// Places every staged write with WeiDU's bookkeeping into `<backupDir>` (relative to the game directory) for
    /// component `component`; `failAfter` stops after that many files, for the rollback test. Returns the count.
    #[napi(catch_unwind)]
    pub fn place(&self, backup_dir: String, component: u32, fail_after: Option<u32>) -> Result<u32> {
        let placed = self
            .session
            .place(&backup_dir, component, fail_after.map(|n| n as usize))
            .or_throw()?;
        to_u32(placed, "placed count")
    }

    /// The game directory as opened.
    #[napi(getter, catch_unwind)]
    pub fn game_dir(&self) -> String {
        self.session.game_dir().to_string_lossy().into_owned()
    }
}
