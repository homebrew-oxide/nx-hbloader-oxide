// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! The jump into a program and the way back.

use core::arch::naked_asm;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use nx::ResultCode;
use nx::sys::loader::ConfigEntry;
use nx::sys::start::initial_stack_pointer;
use nx::sys::tls;

/// The part of the thread-local region that is not for messages, in 64-bit words.
type ThreadRegion = [AtomicU64; 0x20];

/// What the loader itself has in its thread-local region. Programs replace it.
static THREAD_REGION: ThreadRegion = [const { AtomicU64::new(0) }; 0x20];

/// Where the stack of every program starts.
static STACK_TOP: AtomicUsize = AtomicUsize::new(0);

fn thread_region() -> &'static ThreadRegion {
    // SAFETY: the region has 0x200 bytes and is valid as long as the main thread runs, which is
    // the only one that calls this.
    unsafe { &*tls::region().byte_add(0x100).cast() }
}

fn copy(from: &ThreadRegion, to: &ThreadRegion) {
    for (from, to) in from.iter().zip(to) {
        to.store(from.load(Relaxed), Relaxed);
    }
}

pub fn save_thread_region() {
    copy(thread_region(), &THREAD_REGION);
}

/// Runs a program on an empty stack. The loader goes on in [`returned`].
///
/// # Safety
///
/// The address must be the entry point of a program, and the entries must be a list for it.
pub unsafe fn enter(entries: *const ConfigEntry, entry: usize) -> ! {
    STACK_TOP.store(initial_stack_pointer(), Relaxed);
    // SAFETY: the caller promises the same.
    unsafe { enter_on_empty_stack(entries, u64::MAX, entry) }
}

/// # Safety
///
/// As for [`enter`]. The frames of all callers are lost.
#[unsafe(naked)]
unsafe extern "C" fn enter_on_empty_stack(
    entries: *const ConfigEntry,
    thread: u64,
    entry: usize,
) -> ! {
    // A program can leave with another stack pointer than it got.
    naked_asm!(
        "adrp x8, {stack_top}",
        "ldr x8, [x8, #:lo12:{stack_top}]",
        "mov sp, x8",
        "blr x2",
        "adrp x8, {stack_top}",
        "ldr x8, [x8, #:lo12:{stack_top}]",
        "mov sp, x8",
        "b {returned}",
        stack_top = sym STACK_TOP,
        returned = sym returned,
    )
}

/// A program has returned this result code.
extern "C" fn returned(result: u32) -> ! {
    // Locks need the thread handle in the region, so this comes first.
    copy(&THREAD_REGION, thread_region());
    super::resume(ResultCode::from_raw(result))
}
