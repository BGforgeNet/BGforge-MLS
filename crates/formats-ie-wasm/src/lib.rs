#![warn(
    missing_docs,
    unreachable_pub,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc
)]
//! `formats-ie` built for `wasm32-unknown-unknown` behind a raw C ABI, for the editor and the language server.
//!
//! The host writes an input into memory it got from [`alloc`], calls an export, and reads the result (the output,
//! or the reason for a refusal) from the one buffer [`out_ptr`] and [`out_len`] describe, which the next call
//! replaces. The `core_*` and `doc_*` exports implement the boundary `binary/src/core/boundary.ts` declares: each
//! returns a status, and the output holds what that declaration's row says. The store behind them is
//! [`formats_ie::store`]; this crate only moves bytes and JSON across.
//!
//! A panic traps the instance: the module builds with `panic = "abort"`, and this target has no host to unwind
//! into, so an export cannot catch one. A host treats a trap as the instance lost.

use std::alloc::Layout;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use formats_ie::diagnostic::{Diagnostic, Severity};
use formats_ie::itm::{SectionState, Value, decode};
use formats_ie::store::{self, Failure, Op, Store};
use serde::{Deserialize, Serialize};

mod animation_api;
mod image_api;
mod text_api;
mod tlk_api;
mod tra_api;

thread_local! {
    static TRANSFORMS: RefCell<transform_core::Service> = RefCell::default();
}

/// Prepares source-module graphs from a JSON array of portable transform requests. Each result is ready,
/// pending host snapshots, or refused with source diagnostics. The caller retains its input allocation.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn transform_prepare(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply((|| {
        let requests: Vec<transform_core::Request> = parse(bytes, "transform requests")?;
        let results: Vec<_> = TRANSFORMS.with(|service| {
            let mut service = service.borrow_mut();
            requests.into_iter().map(|request| service.prepare(request)).collect()
        });
        json(&results)
    })())
}

/// Evaluates immutable source bindings from a JSON array, without filesystem or engine callbacks.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn transform_evaluate(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply((|| {
        let requests: Vec<transform_core::EvaluationRequest> = parse(bytes, "evaluation requests")?;
        let results: Vec<_> = requests
            .iter()
            .map(transform_core::EvaluationRequest::evaluate)
            .collect();
        json(&results)
    })())
}

/// Compiles immutable TBAF module snapshots to BAF bytes and authored-source line origins.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn transform_tbaf(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply((|| {
        let requests: Vec<transform_core::Request> = parse(bytes, "TBAF requests")?;
        let results: Vec<_> = TRANSFORMS.with(|service| {
            let mut service = service.borrow_mut();
            requests
                .into_iter()
                .map(|request| service.transform_tbaf(request))
                .collect()
        });
        json(&results)
    })())
}

/// Compiles immutable TD module snapshots to D bytes and authored-source line origins.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn transform_td(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply((|| {
        let requests: Vec<transform_core::Request> = parse(bytes, "TD requests")?;
        let results: Vec<_> = TRANSFORMS.with(|service| {
            let mut service = service.borrow_mut();
            requests
                .into_iter()
                .map(|request| service.transform_td(request))
                .collect()
        });
        json(&results)
    })())
}

/// Parses raw TD buffers into source dialog views, including UTF-16 edit anchors.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn transform_td_source(bytes: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply((|| {
        let sources: Vec<String> = parse(bytes, "TD source buffers")?;
        let results: Vec<_> = sources
            .iter()
            .map(|source| transform_core::td_source::parse_td_source(source).dialog_data())
            .collect();
        json(&results)
    })())
}

/// Returns the bundled Fallout palette in one IMG1 packet without creating a document.
#[unsafe(no_mangle)]
pub extern "C" fn image_default_palette() -> u32 {
    reply(image_api::default_palette())
}

/// Returns a full IMG1 BAM packet with original bytes and BMT1 metadata.
/// Disjoint raw frame spans may share the original byte region; other pixels occupy separate spans.
///
/// # Safety
/// Each pointer must be a distinct initialized block from `alloc` with exactly its declared length.
/// Both allocations transfer to this call, including on refusal. A zero-length inner input uses Rust inflate.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_bam_read(bytes: *mut u8, len: usize, inner: *mut u8, inner_len: usize) -> u32 {
    let owned = if len == 0 {
        Vec::new()
    } else {
        // SAFETY: the host transfers this initialized byte allocation with exactly len capacity.
        unsafe { Vec::from_raw_parts(bytes, len, len) }
    };
    let inflated = if inner_len == 0 {
        Vec::new()
    } else {
        // SAFETY: the distinct second allocation transfers with exactly inner_len capacity.
        unsafe { Vec::from_raw_parts(inner, inner_len, inner_len) }
    };
    reply(image_api::Images::bam_read(owned, inflated))
}

/// Opens an owned image without decoding its frame payloads.
///
/// # Safety
/// The input must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_open(bytes: *const u8, len: usize, format: u32) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply(IMAGES.with(|s| s.borrow_mut().open(bytes, format)))
}

/// Opens an image by consuming its input allocation, including on refusal.
///
/// # Safety
/// `bytes` must be an initialized block from `alloc(len)`. The host must not free or reuse it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_open_owned(bytes: *mut u8, len: usize, format: u32) -> u32 {
    let owned = if len == 0 {
        Vec::new()
    } else {
        // SAFETY: alloc uses the global allocator with byte alignment and exactly len capacity.
        unsafe { Vec::from_raw_parts(bytes, len, len) }
    };
    reply(IMAGES.with(|s| s.borrow_mut().open_owned(owned, format)))
}

/// Opens BAMC with host-inflated bytes, consuming both input allocations even on refusal.
///
/// # Safety
/// Each pointer must be a distinct initialized block from `alloc` with exactly its declared length.
/// Neither block may be freed or reused by the host after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_open_inflated(bytes: *mut u8, len: usize, inner: *mut u8, inner_len: usize) -> u32 {
    let owned = if len == 0 {
        Vec::new()
    } else {
        // SAFETY: the host transfers this initialized byte allocation with exactly len capacity.
        unsafe { Vec::from_raw_parts(bytes, len, len) }
    };
    let inflated = if inner_len == 0 {
        Vec::new()
    } else {
        // SAFETY: the second allocation is distinct and transfers with exactly inner_len capacity.
        unsafe { Vec::from_raw_parts(inner, inner_len, inner_len) }
    };
    reply(IMAGES.with(|s| s.borrow_mut().open_inflated(owned, inflated)))
}

/// Combines six source handles into retained FRM tables; zero denotes a missing member.
///
/// # Safety
/// The input must be a live allocation containing six little-endian u32 handles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_combine(handles: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let handles = unsafe { input(handles, len) };
    reply(IMAGES.with(|s| s.borrow_mut().combine_tables(handles)))
}

/// Creates an editable model from compact metadata and owned pixel spans.
///
/// # Safety
/// Both ranges must be live initialized allocations from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_create(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: the host initialized this live allocation through alloc.
    let options = unsafe { input(options, options_len) };
    reply(IMAGES.with(|s| s.borrow_mut().create(bytes, options)))
}

/// Releases the source and tables owned by an image handle.
#[unsafe(no_mangle)]
pub extern "C" fn image_free(handle: u32) -> u32 {
    reply(IMAGES.with(|s| s.borrow_mut().free(handle)))
}

/// Copies selected frame payloads into one owned IMG1 packet.
///
/// # Safety
/// Indices must be a live initialized allocation of little-endian u32 values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_frames(handle: u32, indices: *const u8, len: usize, known_revision: u32) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let indices = unsafe { input(indices, len) };
    match IMAGES.with(|s| s.borrow_mut().frames(handle, indices, known_revision)) {
        Ok(packet) => {
            OUT.with(|out| *out.borrow_mut() = packet);
            OK
        }
        Err(failure) => reply(Err(failure)),
    }
}

/// Exposes the immutable composed-image packet through the checked output allocation.
#[unsafe(no_mangle)]
pub extern "C" fn image_source_frames(handle: u32) -> u32 {
    match IMAGES.with(|s| s.borrow_mut().source_frames(handle)) {
        Ok(packet) => {
            OUT.with(|out| *out.borrow_mut() = packet);
            OK
        }
        Err(failure) => reply(Err(failure)),
    }
}

/// Runs an image document operation with compact JSON options.
///
/// # Safety
/// Options must be a live initialized allocation from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_call(handle: u32, options: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let options = unsafe { input(options, len) };
    reply(IMAGES.with(|s| s.borrow_mut().call(handle, options)))
}

/// Encodes owned pixels described by compact frame metadata.
///
/// # Safety
/// Both ranges must be live initialized allocations from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image_encode(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: the host initialized this live allocation through alloc.
    let options = unsafe { input(options, options_len) };
    reply(IMAGES.with(|s| s.borrow().encode(bytes, options)))
}

/// Reads declarations and set semantics from host-resolved resource bytes.
///
/// # Safety
/// Both ranges must be live initialized allocations from [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn animation_call(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: the host initialized this live allocation through alloc.
    let options = unsafe { input(options, options_len) };
    reply(animation_api::call(bytes, options))
}

/// Initializes the TLK raw lookup paths once per instance.
#[unsafe(no_mangle)]
pub extern "C" fn tlk_warm() -> u32 {
    reply(TLKS.with(|tables| tables.borrow_mut().warm()))
}

/// Opens owned TLK bytes, optionally backed by an external immutable file.
///
/// # Safety
/// The byte range must be a live allocation initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tlk_open(bytes: *const u8, len: usize, file_size: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply(TLKS.with(|tables| tables.borrow_mut().open(bytes, file_size)))
}

/// Resolves one entry to a checked raw byte range.
///
/// # Safety
/// The entry range must be a live allocation initialized through [`alloc`], or empty for an owned entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tlk_range(handle: u32, index: usize, entry: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc, or supplied an empty range.
    let entry = unsafe { input(entry, len) };
    reply(TLKS.with(|tables| tables.borrow().range(handle, index, entry)))
}

/// Runs one TLK operation, returning only its requested projection.
///
/// # Safety
/// The operation range must be a live allocation initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tlk_call(handle: u32, operation: *const u8, len: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let operation = unsafe { input(operation, len) };
    reply(TLKS.with(|tables| tables.borrow_mut().call(handle, operation)))
}

/// Replaces a TLK handle's bytes with a full file or its entry-table prefix.
///
/// # Safety
/// The byte range must be a live allocation initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tlk_load(handle: u32, bytes: *const u8, len: usize, file_size: usize) -> u32 {
    // SAFETY: the host initialized this live allocation through alloc.
    let bytes = unsafe { input(bytes, len) };
    reply(TLKS.with(|tables| tables.borrow_mut().load(handle, bytes, file_size)))
}

/// Reads at most 2,048 raw entries in the compact row transport.
#[unsafe(no_mangle)]
pub extern "C" fn tlk_rows(handle: u32, start: usize, count: usize) -> u32 {
    reply(TLKS.with(|tables| tables.borrow().rows(handle, start, count)))
}

/// Fixed TLK header size for a positioned-source adapter.
#[unsafe(no_mangle)]
pub extern "C" fn tlk_header_size() -> usize {
    formats_ie::tlk::HEADER
}

/// Fixed TLK entry size for a positioned-source adapter.
#[unsafe(no_mangle)]
pub extern "C" fn tlk_entry_size() -> usize {
    formats_ie::tlk::ENTRY
}

/// Reads a complete text resource with the requested consumer policy. Returns views and source diagnostics.
///
/// # Safety
///
/// Both ranges must be live allocations initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn text_read(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: both ranges follow the allocation contract above.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: both ranges follow the allocation contract above.
    let options = unsafe { input(options, options_len) };
    reply(text_api::read(bytes, options))
}

/// Formats a complete text document, retaining text on a refused transformation.
///
/// # Safety
/// Both ranges must be live allocations initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn text_format(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: both ranges follow the allocation contract above.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: both ranges follow the allocation contract above.
    let options = unsafe { input(options, options_len) };
    reply(text_api::format(bytes, options))
}

/// Plans a complete TRA edit without per-entry calls.
///
/// # Safety
/// Both ranges must be live allocations initialized through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn text_edit(bytes: *const u8, len: usize, options: *const u8, options_len: usize) -> u32 {
    // SAFETY: both ranges follow the allocation contract above.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: both ranges follow the allocation contract above.
    let options = unsafe { input(options, options_len) };
    reply(tra_api::edit(bytes, options))
}

thread_local! {
    static OUT: RefCell<Rc<Vec<u8>>> = RefCell::default();
    static STORE: RefCell<Store> = const { RefCell::new(Store::new()) };
    static TLKS: RefCell<tlk_api::Tables> = RefCell::default();
    static IMAGES: RefCell<image_api::Images> = RefCell::default();
}

/// The boundary's `Status` values, copied from its declaration; the smoke test `binary/test/core/exports.test.ts`
/// asserts every status against it.
const OK: u32 = 0;
const REFUSED: u32 = 1;
const BAD_HANDLE: u32 = 2;
const BAD_INPUT: u32 = 3;

/// Allocates `n` bytes for the host to write an input into; null for zero bytes or a length the allocator refuses.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    match Layout::array::<u8>(n) {
        // SAFETY: the layout is valid and non-zero-sized; the host frees the block through `dealloc` with the same
        // length.
        Ok(layout) if n > 0 => unsafe { std::alloc::alloc(layout) },
        _ => std::ptr::null_mut(),
    }
}

/// Frees a block from [`alloc`].
///
/// # Safety
///
/// `p` must come from `alloc(n)` with the same `n`, and must not be freed twice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(p: *mut u8, n: usize) {
    if let Ok(layout) = Layout::array::<u8>(n)
        && n > 0
        && !p.is_null()
    {
        // SAFETY: per this function's contract, `p` was allocated with this layout and is still live.
        unsafe { std::alloc::dealloc(p, layout) }
    }
}

/// Start of the last call's output.
#[unsafe(no_mangle)]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|out| out.borrow().as_ptr())
}

/// Length of the last call's output.
#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    OUT.with(|out| out.borrow().len())
}

/// Decodes the ITM in `p..p + n` and reports only whether it decoded (1) or was refused (0), leaving the output
/// untouched; the decode alone, for timing against a native decode.
///
/// # Safety
///
/// `p..p + n` must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn itm_decode_only(p: *const u8, n: usize) -> i32 {
    // SAFETY: forwarded contract.
    let bytes = unsafe { input(p, n) };
    i32::from(decode(bytes).is_ok())
}

/// `p..p + n` as a slice; empty for `n == 0`, whatever `p` is.
///
/// # Safety
///
/// `p..p + n` must be memory the host wrote through [`alloc`] and has not freed.
unsafe fn input<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if n == 0 {
        return &[];
    }
    // SAFETY: per this function's contract, `p` points at `n` initialized bytes the host owns for this call.
    unsafe { std::slice::from_raw_parts(p, n) }
}

/// Decodes the ITM in `p..p + n`. Returns 1 with the document as JSON in the output, the text `fgbin itm decode`
/// prints, or 0 with the reason the file was refused.
///
/// # Safety
///
/// `p..p + n` must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn itm_decode(p: *const u8, n: usize) -> i32 {
    // SAFETY: forwarded contract.
    let bytes = unsafe { input(p, n) };
    let (status, output) = match decode(bytes) {
        Ok((doc, diagnostics)) => (1, doc.to_json(&diagnostics).into_bytes()),
        Err(refused) => (0, refused.to_string().into_bytes()),
    };
    OUT.with(|out| *out.borrow_mut() = Rc::new(output));
    status
}

/// The formats this build serves, as JSON `CoreInfo`.
#[unsafe(no_mangle)]
pub extern "C" fn core_info() -> u32 {
    let formats = store::formats()
        .into_iter()
        .map(|format| WireFormat {
            id: format.id,
            spec_hash: format.spec_hash,
            sections: format
                .sections
                .iter()
                .zip(0..)
                .map(|(section, id)| WireSectionInfo {
                    id,
                    name: section.id.as_str(),
                    record_size: section.record_size,
                })
                .collect(),
        })
        .collect();
    reply(json(&WireCoreInfo {
        formats,
        text_specs: [formats_ie::ids::SPEC, formats_ie::two_da::SPEC],
        tlk_spec: formats_ie::tlk::SPEC,
    }))
}

/// Opens the bytes `bytes..bytes + len` as a document of the format named by the UTF-8 `format..format +
/// format_len`; JSON `Opened` on success.
///
/// # Safety
///
/// Both ranges must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_open(bytes: *const u8, len: usize, format: *const u8, format_len: usize) -> u32 {
    // SAFETY: forwarded contract.
    let bytes = unsafe { input(bytes, len) };
    // SAFETY: forwarded contract.
    let format = unsafe { input(format, format_len) };
    reply_format(
        text(format).unwrap_or(""),
        with_store(|store| {
            let (handle, diagnostics) = store.open(text(format)?, bytes)?;
            json(&WireOpened {
                handle,
                layout: wire_layout(store, handle)?,
                diagnostics: wire_diagnostics(store.format(handle)?, &diagnostics),
            })
        }),
    )
}

/// Creates a document from section arrays of field-name/value maps, or an empty document from `[]`.
/// The values are wire values, not a JSON snapshot envelope. Returns JSON `Opened`.
///
/// # Safety
///
/// Both input ranges must be live allocations filled by the host through [`alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_create(format: *const u8, format_len: usize, records: *const u8, len: usize) -> u32 {
    // SAFETY: forwarded contract.
    let format = unsafe { input(format, format_len) };
    // SAFETY: forwarded contract.
    let records = unsafe { input(records, len) };
    reply_format(
        text(format).unwrap_or(""),
        with_store(|store| {
            let format = text(format)?;
            if !matches!(format, "itm" | "spl" | "eff" | "cre") {
                return Err(Failure::BadInput(format!("unknown format {format:?}")));
            }
            let records: Vec<Vec<BTreeMap<String, WireValue>>> =
                serde_json::from_slice(records).map_err(|error| Failure::BadInput(error.to_string()))?;
            let records: Vec<Vec<BTreeMap<String, Value>>> = records
                .into_iter()
                .map(|rows| {
                    rows.into_iter()
                        .map(|row| row.into_iter().map(|(name, value)| (name, value.into())).collect())
                        .collect()
                })
                .collect();
            let bytes = match format {
                "cre" => formats_ie::cre::create(&records),
                "eff" => formats_ie::eff::create(&records),
                "spl" => formats_ie::spl::create(&records),
                _ => formats_ie::itm::create(&records),
            }
            .map_err(|error| Failure::Refused(vec![error]))?;
            let (handle, diagnostics) = store.open(format, &bytes)?;
            json(&WireOpened {
                handle,
                layout: wire_layout(store, handle)?,
                diagnostics: wire_diagnostics(format, &diagnostics),
            })
        }),
    )
}

/// Frees a document; the output is empty.
#[unsafe(no_mangle)]
pub extern "C" fn doc_free(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.free(h).map(|()| Vec::new())))
}

/// The working bytes, raw.
#[unsafe(no_mangle)]
pub extern "C" fn doc_bytes(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.bytes(h).map(<[u8]>::to_vec)))
}

/// Where the document's records lie, as JSON `Layout`.
#[unsafe(no_mangle)]
pub extern "C" fn doc_layout(h: u32) -> u32 {
    reply_doc(h, with_store(|store| json(&wire_layout(store, h)?)))
}

/// A field of record `index` of `section`, named by the UTF-8 `name..name + name_len`, as JSON `Value`.
///
/// # Safety
///
/// `name..name + name_len` must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_get(h: u32, section: u32, index: u32, name: *const u8, name_len: usize) -> u32 {
    // SAFETY: forwarded contract.
    let name = unsafe { input(name, name_len) };
    reply_doc(
        h,
        with_store(|store| {
            let value = store.get(h, section, wide(index)?, text(name)?)?;
            json(&WireValue::from(value))
        }),
    )
}

/// Sets a field of record `index` of `section` to the JSON `Value` in `value..value + value_len`; the output is
/// empty.
///
/// # Safety
///
/// Both ranges must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_set(
    h: u32,
    section: u32,
    index: u32,
    name: *const u8,
    name_len: usize,
    value: *const u8,
    value_len: usize,
) -> u32 {
    // SAFETY: forwarded contract.
    let name = unsafe { input(name, name_len) };
    // SAFETY: forwarded contract.
    let value = unsafe { input(value, value_len) };
    reply_doc(
        h,
        with_store(|store| {
            let value: WireValue = parse(value, "value")?;
            store.set(h, section, wide(index)?, text(name)?, &value.into())?;
            Ok(Vec::new())
        }),
    )
}

/// Runs the JSON `Op` in `op..op + op_len`; JSON `OpResult` on success.
///
/// # Safety
///
/// `op..op + op_len` must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_op(h: u32, op: *const u8, op_len: usize) -> u32 {
    // SAFETY: forwarded contract.
    let op = unsafe { input(op, op_len) };
    reply_doc(
        h,
        with_store(|store| {
            let op: WireOp = parse(op, "op")?;
            let index = store.op(h, &op.into())?;
            json(&WireOpResult {
                layout: wire_layout(store, h)?,
                index,
            })
        }),
    )
}

/// Every finding about the document as it stands, as JSON `Diagnostic[]`.
#[unsafe(no_mangle)]
pub extern "C" fn doc_validate(h: u32) -> u32 {
    reply_doc(
        h,
        with_store(|store| json(&wire_diagnostics(store.format(h)?, &store.validate(h)?))),
    )
}

/// The document encoded canonically, raw.
#[unsafe(no_mangle)]
pub extern "C" fn doc_write(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.write(h)))
}

/// Replaces the document with a fresh read of `bytes..bytes + len`, one undo step; JSON `DocState` on success.
///
/// # Safety
///
/// `bytes..bytes + len` must be memory the host wrote through [`alloc`] and has not freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_replace_bytes(h: u32, bytes: *const u8, len: usize) -> u32 {
    // SAFETY: forwarded contract.
    let bytes = unsafe { input(bytes, len) };
    reply_doc(
        h,
        with_store(|store| {
            let diagnostics = store.replace_bytes(h, bytes)?;
            doc_state(store, h, &diagnostics)
        }),
    )
}

/// Opens a group: the calls until [`doc_group_end`] are one undo step. The output is empty.
#[unsafe(no_mangle)]
pub extern "C" fn doc_group_begin(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.group_begin(h).map(|()| Vec::new())))
}

/// Closes the open group. The output is empty.
#[unsafe(no_mangle)]
pub extern "C" fn doc_group_end(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.group_end(h).map(|()| Vec::new())))
}

/// Steps the journal back; JSON `DocState` with no diagnostics on success.
#[unsafe(no_mangle)]
pub extern "C" fn doc_undo(h: u32) -> u32 {
    reply_doc(
        h,
        with_store(|store| {
            store.undo(h)?;
            doc_state(store, h, &[])
        }),
    )
}

/// Steps the journal forward; JSON `DocState` with no diagnostics on success.
#[unsafe(no_mangle)]
pub extern "C" fn doc_redo(h: u32) -> u32 {
    reply_doc(
        h,
        with_store(|store| {
            store.redo(h)?;
            doc_state(store, h, &[])
        }),
    )
}

/// Whether the document is dirty and can undo or redo, as JSON `Journal`.
#[unsafe(no_mangle)]
pub extern "C" fn doc_journal(h: u32) -> u32 {
    reply_doc(
        h,
        with_store(|store| {
            let journal = store.journal(h)?;
            json(&WireJournal {
                dirty: journal.dirty,
                can_undo: journal.can_undo,
                can_redo: journal.can_redo,
            })
        }),
    )
}

/// Records the current journal position as the saved one. The output is empty.
#[unsafe(no_mangle)]
pub extern "C" fn doc_mark_saved(h: u32) -> u32 {
    reply_doc(h, with_store(|store| store.mark_saved(h).map(|()| Vec::new())))
}

fn with_store<T>(call: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|store| call(&mut store.borrow_mut()))
}

/// Puts a call's output in the buffer and returns its status: the output on success, the diagnostics as JSON on a
/// refusal, a message otherwise.
fn reply(result: Result<Vec<u8>, Failure>) -> u32 {
    reply_format("", result)
}

fn reply_doc(h: u32, result: Result<Vec<u8>, Failure>) -> u32 {
    let format = with_store(|store| store.format(h).unwrap_or(""));
    reply_format(format, result)
}

fn reply_format(format: &str, result: Result<Vec<u8>, Failure>) -> u32 {
    let (status, output) = match result {
        Ok(output) => (OK, output),
        Err(Failure::Refused(diagnostics)) => match json(&wire_diagnostics(format, &diagnostics)) {
            Ok(output) => (REFUSED, output),
            Err(failure) => (BAD_INPUT, failure.to_string().into_bytes()),
        },
        Err(failure @ Failure::BadHandle(_)) => (BAD_HANDLE, failure.to_string().into_bytes()),
        Err(failure @ Failure::BadInput(_)) => (BAD_INPUT, failure.to_string().into_bytes()),
    };
    OUT.with(|out| *out.borrow_mut() = Rc::new(output));
    status
}

fn json(value: &impl Serialize) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(value).map_err(|error| Failure::BadInput(format!("the reply did not encode: {error}")))
}

fn parse<'a, T: Deserialize<'a>>(bytes: &'a [u8], what: &str) -> Result<T, Failure> {
    serde_json::from_slice(bytes)
        .map_err(|error| Failure::BadInput(format!("the {what} is not valid JSON for it: {error}")))
}

fn text(bytes: &[u8]) -> Result<&str, Failure> {
    std::str::from_utf8(bytes).map_err(|error| Failure::BadInput(format!("a name is not UTF-8: {error}")))
}

/// A record index from the host as a `usize`, which holds every `u32` on the targets this builds for.
fn wide(index: u32) -> Result<usize, Failure> {
    usize::try_from(index).map_err(|error| Failure::BadInput(format!("record index {index}: {error}")))
}

fn doc_state(store: &Store, h: u32, diagnostics: &[Diagnostic]) -> Result<Vec<u8>, Failure> {
    json(&WireDocState {
        layout: wire_layout(store, h)?,
        diagnostics: wire_diagnostics(store.format(h)?, diagnostics),
    })
}

fn wire_layout(store: &Store, h: u32) -> Result<WireLayout, Failure> {
    let layout = store.layout(h)?;
    let sections = layout
        .sections
        .iter()
        .zip(0..)
        .map(|(section, id)| {
            let (name, record_size) = (section.info.id.as_str(), section.info.record_size);
            match section.state {
                SectionState::Readable { offset, count } => WireSection::Readable {
                    id,
                    name,
                    record_size,
                    offset,
                    count,
                },
                SectionState::Unreadable => WireSection::Unreadable { id, name, record_size },
            }
        })
        .collect();
    let effect_ranges = layout
        .effect_ranges
        .iter()
        .map(|range| WireEffectRange {
            owner_section: range.owner_section,
            owner_index: range.owner_index,
            start: range.start,
            count: range.count,
        })
        .collect();
    Ok(WireLayout {
        sections,
        effect_ranges,
        structure_editable: layout.structure_editable,
    })
}

fn wire_diagnostics(format: &str, diagnostics: &[Diagnostic]) -> Vec<WireDiagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| WireDiagnostic {
            severity: match diagnostic.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            },
            code: diagnostic.code.as_str(),
            message: diagnostic.message.clone(),
            // Resolve paths in this document's section order.
            path: diagnostic.path.and_then(|path| {
                Some(WirePath {
                    section: store::section_number(format, path.section)?,
                    index: path.index,
                    field: path.field,
                })
            }),
        })
        .collect()
}

#[derive(Debug, Serialize)]
struct WireCoreInfo {
    formats: Vec<WireFormat>,
    #[serde(rename = "textSpecs")]
    text_specs: [&'static str; 2],
    #[serde(rename = "tlkSpec")]
    tlk_spec: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireFormat {
    id: &'static str,
    spec_hash: &'static str,
    sections: Vec<WireSectionInfo>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireSectionInfo {
    id: u32,
    name: &'static str,
    record_size: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireLayout {
    sections: Vec<WireSection>,
    effect_ranges: Vec<WireEffectRange>,
    structure_editable: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "lowercase", rename_all_fields = "camelCase")]
enum WireSection {
    Readable {
        id: u32,
        name: &'static str,
        record_size: usize,
        offset: usize,
        count: usize,
    },
    Unreadable {
        id: u32,
        name: &'static str,
        record_size: usize,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireEffectRange {
    owner_section: u32,
    owner_index: usize,
    start: usize,
    count: usize,
}

#[derive(Debug, Serialize)]
struct WireDiagnostic {
    severity: &'static str,
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<WirePath>,
}

#[derive(Debug, Serialize)]
struct WirePath {
    section: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct WireDocState {
    layout: WireLayout,
    diagnostics: Vec<WireDiagnostic>,
}

#[derive(Debug, Serialize)]
struct WireOpened {
    handle: u32,
    layout: WireLayout,
    diagnostics: Vec<WireDiagnostic>,
}

#[derive(Debug, Serialize)]
struct WireOpResult {
    layout: WireLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WireJournal {
    dirty: bool,
    can_undo: bool,
    can_redo: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum WireValue {
    Int { value: i64 },
    Chars { bytes: Vec<u8> },
    Ints { values: Vec<i64> },
}

impl From<Value> for WireValue {
    fn from(value: Value) -> Self {
        match value {
            Value::Int(value) => Self::Int { value },
            Value::Chars(bytes) => Self::Chars { bytes },
            Value::Ints(values) => Self::Ints { values },
        }
    }
}

impl From<WireValue> for Value {
    fn from(value: WireValue) -> Self {
        match value {
            WireValue::Int { value } => Self::Int(value),
            WireValue::Chars { bytes } => Self::Chars(bytes),
            WireValue::Ints { values } => Self::Ints(values),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum WireOp {
    Add {
        section: u32,
    },
    Insert {
        section: u32,
        at: usize,
    },
    Remove {
        section: u32,
        index: usize,
    },
    Duplicate {
        section: u32,
        index: usize,
    },
    Reorder {
        section: u32,
        index: usize,
        to: usize,
    },
    AddChild {
        owner_section: u32,
        owner_index: usize,
        section: u32,
    },
    InsertChild {
        owner_section: u32,
        owner_index: usize,
        section: u32,
        at: usize,
    },
}

impl From<WireOp> for Op {
    fn from(op: WireOp) -> Self {
        match op {
            WireOp::Add { section } => Self::Add { section },
            WireOp::Insert { section, at } => Self::Insert { section, at },
            WireOp::Remove { section, index } => Self::Remove { section, index },
            WireOp::Duplicate { section, index } => Self::Duplicate { section, index },
            WireOp::Reorder { section, index, to } => Self::Reorder { section, index, to },
            WireOp::AddChild {
                owner_section,
                owner_index,
                section,
            } => Self::AddChild {
                owner_section,
                owner_index,
                section,
            },
            WireOp::InsertChild {
                owner_section,
                owner_index,
                section,
                at,
            } => Self::InsertChild {
                owner_section,
                owner_index,
                section,
                at,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{WireOp, WireValue, parse};
    use formats_ie::itm::Value;
    use formats_ie::store::{Failure, Op};

    #[test]
    fn ops_parse_from_the_boundary_json() {
        let op: WireOp = parse(
            br#"{"op":"insertChild","ownerSection":1,"ownerIndex":2,"section":2,"at":3}"#,
            "op",
        )
        .unwrap();
        assert_eq!(
            Op::from(op),
            Op::InsertChild {
                owner_section: 1,
                owner_index: 2,
                section: 2,
                at: 3
            }
        );
        let op: WireOp = parse(br#"{"op":"reorder","section":1,"index":0,"to":1}"#, "op").unwrap();
        assert_eq!(
            Op::from(op),
            Op::Reorder {
                section: 1,
                index: 0,
                to: 1
            }
        );
    }

    #[test]
    fn an_unknown_op_field_or_value_kind_is_bad_input() {
        for json in [
            r#"{"op":"move","section":1}"#.as_bytes(),
            br#"{"op":"add","section":1,"at":0}"#,
            br#"{"op":"remove","section":1,"index":-1}"#,
        ] {
            assert!(matches!(parse::<WireOp>(json, "op"), Err(Failure::BadInput(_))));
        }
        for json in [
            r#"{"kind":"text","value":"x"}"#.as_bytes(),
            br#"{"kind":"int","value":1.5}"#,
            br#"{"kind":"chars","bytes":[256]}"#,
        ] {
            assert!(matches!(parse::<WireValue>(json, "value"), Err(Failure::BadInput(_))));
        }
    }

    #[test]
    fn values_cross_in_both_directions() {
        let value: WireValue = parse(br#"{"kind":"chars","bytes":[83,87,1]}"#, "value").unwrap();
        assert_eq!(Value::from(value), Value::Chars(vec![83, 87, 1]));
        let out = serde_json::to_string(&WireValue::from(Value::Ints(vec![1, -2]))).unwrap();
        assert_eq!(out, r#"{"kind":"ints","values":[1,-2]}"#);
    }

    #[test]
    fn constructor_accepts_records_and_rejects_invalid_wire_values() {
        fn create(records: &[u8]) -> u32 {
            let format = b"itm";
            let f = super::alloc(format.len());
            let r = super::alloc(records.len());
            assert!(!f.is_null() && !r.is_null());
            // SAFETY: the new allocation is disjoint from the source and sized for it.
            unsafe { std::ptr::copy_nonoverlapping(format.as_ptr(), f, format.len()) };
            // SAFETY: the new allocation is disjoint from the source and sized for it.
            unsafe { std::ptr::copy_nonoverlapping(records.as_ptr(), r, records.len()) };
            // SAFETY: both allocations are initialized and live for the call.
            let status = unsafe { super::doc_create(f, format.len(), r, records.len()) };
            // SAFETY: this frees the allocation once, with its original size.
            unsafe { super::dealloc(f, format.len()) };
            // SAFETY: this frees the allocation once, with its original size.
            unsafe { super::dealloc(r, records.len()) };
            status
        }
        for records in [
            b"[]".as_slice(),
            br#"[[{"price":{"kind":"int","value":42},"inventoryIcon":{"kind":"chars","bytes":[65,0,255]}}],[],[]]"#,
        ] {
            assert_eq!(create(records), super::OK);
            let opened: serde_json::Value = super::OUT.with(|out| serde_json::from_slice(&out.borrow()).unwrap());
            let handle = u32::try_from(opened["handle"].as_u64().unwrap()).unwrap();
            assert_eq!(super::doc_write(handle), super::OK);
            assert_eq!(super::doc_free(handle), super::OK);
        }
        assert_eq!(
            create(br#"[[{"price":{"kind":"int","value":-1}}],[],[]]"#),
            super::REFUSED
        );
        assert_eq!(
            create(br#"[[{"inventoryIcon":{"kind":"chars","bytes":[256]}}],[],[]]"#),
            super::BAD_INPUT
        );
        assert_eq!(create(br#"{}"#), super::BAD_INPUT);
    }
}
