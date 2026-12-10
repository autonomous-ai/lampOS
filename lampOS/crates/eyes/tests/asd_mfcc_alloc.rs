//! The eyes' own MFCCs for Light-ASD (`LAMP_EYES_ASD_MFCC=own`,
//! `lamp_eyes::asd::mfcc`) allocate nothing per block once their buffers
//! have grown: every allocation this test's thread makes is counted while
//! 10 s of 20 ms blocks go through `Filler` into a read's ring.
//!
//! A test binary of its own, as its counting allocator serves the whole
//! binary.
#![allow(unsafe_code)]

use lamp_eyes::asd::{
    Counts, Sound,
    mfcc::{Filler, Target},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::{Arc, Mutex},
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
fn a_block_allocates_nothing_once_the_buffers_have_grown() {
    let target = Target {
        sound: Arc::new(Mutex::new(Sound::default())),
        counts: Arc::new(Mutex::new(Counts::default())),
        open: Arc::new(true.into()),
    };
    // A second of made-up sound, given again and again.
    let blocks: Vec<Vec<i16>> = (0..50u64)
        .map(|k| {
            (0..320u64)
                .map(|i| ((((k * 320 + i) * 7_919) % 4_001) as i64 - 2_000) as i16)
                .collect()
        })
        .collect();
    let mut filler = Filler::new();
    let mut sequence = 0u64;
    let mut give = |filler: &mut Filler, blocks_given: u64| {
        for _ in 0..blocks_given {
            // Published 30 to 90 ms after each block's end.
            let at_us = (sequence + 1) * 20_000 + 30_000 + (sequence * 7_919) % 60_000;
            filler.block(
                &blocks[(sequence % 50) as usize],
                sequence,
                at_us,
                false,
                &target,
            );
            sequence += 1;
        }
    };
    // 6 s: the ring of 2 s, the 5 s of delays and the locks have grown.
    give(&mut filler, 300);
    let before = ALLOCATIONS.with(Cell::get);
    give(&mut filler, 500);
    let after = ALLOCATIONS.with(Cell::get);
    assert_eq!(after - before, 0, "allocations in 10 s of blocks");
    assert_eq!(filler.made, 1_598);
}
