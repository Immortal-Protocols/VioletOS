//! Zeroing memory that held a key or a passcode. A plain `fill(0)` just
//! before the memory goes away is a dead store, and the compiler may drop it.
//! In its own file so that a service without the rest of crypt/ can take it
//! (services/wipe.h is the same for C). tools/test_secret_wipes.py checks that
//! the writes stay in optimized code, and that the places that hold secrets use it.
#![allow(dead_code)]
use core::ptr::write_volatile;
use core::sync::atomic::{compiler_fence, Ordering};

/// Zero memory in a way the compiler may not drop as a dead store.
pub fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        unsafe { write_volatile(x, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}
pub fn wipe_words(b: &mut [u32]) {
    for x in b.iter_mut() {
        unsafe { write_volatile(x, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}
