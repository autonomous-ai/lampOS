//! Light-ASD's head (`pai_eyes::asd::Head::scores`) allocates a few
//! buffers a read, not a few a frame: every allocation this test's thread
//! makes is counted while a second of 25 frames is scored. Before its
//! inputs were batched, each GRU step allocated four (its two gate sums, its
//! new state and a copy of it), 200 a read, and the frames were
//! vectors of their own.
//!
//! A test binary of its own, as its counting allocator serves the whole
//! binary.
#![allow(unsafe_code)]

use pai_eyes::{
    asd::Head,
    npu::asd::{EMBEDDING, FRAMES},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    /// Allocations made on this thread.
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

fn counted() {
    // A thread being torn down has no counter left: nothing to count.
    let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
}

/// The system's allocator, each allocation counted on its thread.
struct Counting;

// SAFETY: every call goes to the system allocator unchanged; only a
// thread-local count, which allocates nothing, is added.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        counted();
        // SAFETY: the caller keeps `GlobalAlloc::alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        counted();
        // SAFETY: the caller keeps `GlobalAlloc::alloc_zeroed`'s contract.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        counted();
        // SAFETY: the caller keeps `GlobalAlloc::realloc`'s contract.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps `GlobalAlloc::dealloc`'s contract.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

#[test]
fn a_read_allocates_a_few_buffers_not_a_few_a_frame() {
    let n = EMBEDDING;
    let count = 2 * (2 * 3 * n * n + 2 * 3 * n) + 2 * n + 2;
    let numbers: Vec<f32> = (0..count)
        .map(|i| ((i * 7_919) % 1_001) as f32 / 5_000.0 - 0.1)
        .collect();
    let head = Head::from_numbers(n, &numbers).unwrap();
    let audio: Vec<f32> = (0..FRAMES * n)
        .map(|i| ((i * 31) % 97) as f32 / 50.0 - 1.0)
        .collect();
    let visual: Vec<f32> = (0..FRAMES * n)
        .map(|i| ((i * 17) % 89) as f32 / 45.0 - 1.0)
        .collect();
    let before = ALLOCATIONS.with(Cell::get);
    let scores = head.scores(&audio, &visual).unwrap();
    let after = ALLOCATIONS.with(Cell::get);
    assert_eq!(scores.len(), FRAMES);
    assert!(
        after - before <= 12,
        "{} allocations for a read of {FRAMES} frames",
        after - before
    );
}
