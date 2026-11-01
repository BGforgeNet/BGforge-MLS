#![warn(
    missing_docs,
    unreachable_pub,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc
)]
//! `formats-ie` built for `wasm32-unknown-unknown` behind a raw C ABI, for the editor and the language server.
//!
//! The host writes an input into memory it got from [`alloc`], calls a decoder, and reads the result (the output,
//! or the reason for a refusal) from the one buffer [`out_ptr`] and [`out_len`] describe, which the next call
//! replaces.

use std::alloc::Layout;
use std::cell::RefCell;

use formats_ie::itm::decode;

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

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
    OUT.with(|out| *out.borrow_mut() = output);
    status
}
