//! The C ABI. The caller writes a request into memory from [`fairshare_alloc`], and gives it and
//! the answer back with [`fairshare_free`].
//!
//! A request is the length of its JSON (four bytes, little endian), the JSON, then the bytes that
//! go with it. An answer is the same after the length of all that follows.

use std::alloc::{Layout, alloc, dealloc, handle_alloc_error};

use zeroize::Zeroize;

use crate::Reply;

const LENGTH: usize = size_of::<u32>();

fn layout(length: usize) -> Layout {
    // Nothing the app sends comes near `isize::MAX`.
    Layout::array::<u8>(length.max(1)).expect("a size that fits")
}

/// Memory for a request of `length` bytes.
#[expect(unsafe_code, reason = "exported to the app")]
#[unsafe(no_mangle)]
pub extern "C" fn fairshare_alloc(length: usize) -> *mut u8 {
    let layout = layout(length);
    // SAFETY: the layout is never empty.
    let memory = unsafe { alloc(layout) };
    if memory.is_null() {
        handle_alloc_error(layout);
    }
    memory
}

/// Wipes and frees `length` bytes: a request, or an answer with its first four bytes.
///
/// # Safety
///
/// `memory` comes from this library with this `length` and is not used again.
#[expect(unsafe_code, reason = "exported to the app")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairshare_free(memory: *mut u8, length: usize) {
    // SAFETY: the caller's promise.
    unsafe {
        std::slice::from_raw_parts_mut(memory, length).zeroize();
        dealloc(memory, layout(length));
    }
}

/// Runs the request in `length` bytes at `memory` and answers in new memory.
///
/// # Safety
///
/// `memory` holds `length` bytes that nothing writes to meanwhile.
#[expect(unsafe_code, reason = "exported to the app")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fairshare_call(memory: *const u8, length: usize) -> *mut u8 {
    // SAFETY: the caller's promise.
    let request = unsafe { std::slice::from_raw_parts(memory, length) };
    let (json, data) = split(request).unwrap_or_default();
    let mut reply = crate::call(json, data);
    let answer = write(&reply);
    reply.json.zeroize();
    reply.data.zeroize();
    answer
}

fn split(request: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = request.split_first_chunk::<LENGTH>()?;
    rest.split_at_checked(usize::try_from(u32::from_le_bytes(*length)).ok()?)
}

fn write(Reply { json, data }: &Reply) -> *mut u8 {
    let total = LENGTH + json.len() + data.len();
    let memory = fairshare_alloc(LENGTH + total);
    // SAFETY: just allocated with this size.
    #[expect(unsafe_code, reason = "the answer is the caller's from here on")]
    let answer = unsafe {
        memory.write_bytes(0, LENGTH + total);
        std::slice::from_raw_parts_mut(memory, LENGTH + total)
    };
    let (head, rest) = answer.split_at_mut(LENGTH);
    head.copy_from_slice(&size(total));
    let (head, rest) = rest.split_at_mut(LENGTH);
    head.copy_from_slice(&size(json.len()));
    let (text, bytes) = rest.split_at_mut(json.len());
    text.copy_from_slice(json);
    bytes.copy_from_slice(data);
    memory
}

fn size(length: usize) -> [u8; LENGTH] {
    // Files are at most 10 MB and records far below that.
    u32::try_from(length)
        .expect("a size that fits")
        .to_le_bytes()
}

/// `crypto.getRandomValues`, which the page hands over when it starts the module.
#[cfg(target_arch = "wasm32")]
pub fn browser(bytes: &mut [u8]) {
    #[expect(unsafe_code, reason = "imported from the page")]
    #[link(wasm_import_module = "app")]
    unsafe extern "C" {
        fn random(memory: *mut u8, length: usize);
    }
    // SAFETY: the page fills exactly these bytes.
    #[expect(unsafe_code, reason = "imported from the page")]
    unsafe {
        random(bytes.as_mut_ptr(), bytes.len());
    }
}
