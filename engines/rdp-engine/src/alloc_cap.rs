//! A memory ceiling for the whole helper process (RDP_TLS_GFX_R1 B-1).
//!
//! IronRDP bounds the graphics pipeline's surfaces and cache (256 MiB) and each allocation it makes from a server
//! size, but not their sum with the transient decode buffers (ClearCodec output and its copy, Progressive tile
//! state, ZGFX output, dynamic-channel reassembly). One helper serves one tab, so a hostile or broken server can only
//! hurt that tab, but on a 16 GB machine with many tabs a gigabyte per helper is an availability problem. So the
//! process gets a ceiling:
//!
//! - the global allocator counts every live byte; an allocation that would pass [`HARD_LIMIT`] is refused, which
//!   aborts the helper (Rust's allocation-failure handler) and the app shows that the engine stopped;
//! - the session loop checks the high-water mark after every server message against [`SOFT_LIMIT`] and ends the
//!   session with a clear message first, which is what normally happens.
//!
//! The only `unsafe` in the helper: the `GlobalAlloc` impl, which forwards to the system allocator unchanged.
//!
//! Numbers: proposed, not measured against a 4K GNOME session (an honest 4K desktop needs roughly the 33 MiB image,
//! one or two 33 MiB surfaces, the 16 MiB small cache and about 120 MiB of Progressive tile state).

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// Above this the helper aborts (the allocation is refused).
pub const HARD_LIMIT: usize = 768 << 20;
/// Above this (high-water mark) the session ends cleanly with a message.
pub const SOFT_LIMIT: usize = 512 << 20;

/// Live and peak byte counts with a limit. One global instance backs the allocator; tests make their own.
pub struct Budget {
    in_use: AtomicUsize,
    peak: AtomicUsize,
    limit: AtomicUsize,
    refused: AtomicBool,
}

impl Budget {
    pub const fn new() -> Budget {
        Budget {
            in_use: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            limit: AtomicUsize::new(usize::MAX),
            refused: AtomicBool::new(false),
        }
    }

    pub fn set_limit(&self, bytes: usize) {
        self.limit.store(bytes, Relaxed);
    }

    /// Takes `n` bytes from the budget; `false` (nothing taken) when that would pass the limit.
    fn reserve(&self, n: usize) -> bool {
        let now = self.in_use.fetch_add(n, Relaxed).saturating_add(n);
        if now > self.limit.load(Relaxed) {
            self.in_use.fetch_sub(n, Relaxed);
            self.refused.store(true, Relaxed);
            return false;
        }
        self.peak.fetch_max(now, Relaxed);
        true
    }

    fn release(&self, n: usize) {
        self.in_use.fetch_sub(n, Relaxed);
    }

    #[cfg(test)]
    fn in_use(&self) -> usize {
        self.in_use.load(Relaxed)
    }

    pub fn peak(&self) -> usize {
        self.peak.load(Relaxed)
    }
}

impl Default for Budget {
    fn default() -> Budget {
        Budget::new()
    }
}

pub static BUDGET: Budget = Budget::new();

/// The system allocator, counted against [`BUDGET`].
pub struct Capped;

// SAFETY: every method forwards to `System` with the caller's arguments unchanged, and returns null (which the
// `GlobalAlloc` contract allows) only without having allocated. The counters are plain atomics.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !BUDGET.reserve(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: forwarded unchanged (the caller upholds `alloc`'s contract).
        let p = unsafe { System.alloc(layout) };
        if p.is_null() {
            BUDGET.release(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !BUDGET.reserve(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: forwarded unchanged.
        let p = unsafe { System.alloc_zeroed(layout) };
        if p.is_null() {
            BUDGET.release(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded unchanged (`ptr` came from this allocator with `layout`).
        unsafe { System.dealloc(ptr, layout) };
        BUDGET.release(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let old = layout.size();
        if new_size > old && !BUDGET.reserve(new_size - old) {
            return std::ptr::null_mut();
        }
        // SAFETY: forwarded unchanged.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if p.is_null() {
            if new_size > old {
                BUDGET.release(new_size - old);
            }
        } else if new_size < old {
            BUDGET.release(old - new_size);
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_refuses_past_its_limit_and_keeps_the_peak() {
        let b = Budget::new();
        b.set_limit(100);
        assert!(b.reserve(60));
        assert!(b.reserve(40));
        assert!(!b.reserve(1), "101 > 100");
        assert_eq!(b.in_use(), 100, "a refused reservation takes nothing");
        assert!(b.refused.load(Relaxed));
        b.release(70);
        assert!(b.reserve(50));
        assert_eq!(b.in_use(), 80);
        assert_eq!(b.peak(), 100);
        // A huge request can't wrap the counter around into "fits".
        assert!(!b.reserve(usize::MAX));
        assert_eq!(b.in_use(), 80);
    }

    #[test]
    fn the_process_allocator_counts_live_bytes() {
        // Other test threads allocate and free concurrently: only the high-water mark is certain.
        let v = vec![1u8; 8 << 20];
        assert!(BUDGET.peak() >= 8 << 20);
        assert_eq!(v[v.len() - 1], 1);
    }
}
