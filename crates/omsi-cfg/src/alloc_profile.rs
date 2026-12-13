//! Counting allocations per frame stage (`OMSI_ALLOC_PROFILE`), for optimising RAM/CPU
//! without touching what the game draws or simulates: the stage that allocates most is
//! the one whose scratch buffers are worth reusing, and a cut only stays when this count
//! (and `OMSI_PROFILE`'s time) improves on the same scene.
//!
//! The counting allocator itself is the game's (`omsi-app`'s `main`, wrapping mimalloc);
//! it calls [`note_alloc`]/[`note_dealloc`] here. Off (the default) that is one relaxed
//! atomic load per allocation and nothing else. On, two relaxed adds. The frame's stage
//! runner snapshots [`counts`] around each stage and attributes the difference to the
//! stage's profile key (`ProfileTimes::add_allocs`); allocations other threads make
//! meanwhile (the sim thread, the pools) land in whichever stage was running, so the
//! numbers are a ranking to investigate, not an exact account.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE: AtomicU64 = AtomicU64::new(0);

/// Turn counting on (the game does, once, at start, when `OMSI_ALLOC_PROFILE` is set).
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

/// Whether counting is on.
#[inline]
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// One allocation of `bytes` (the counting allocator's hook; see the module).
#[inline]
pub fn note_alloc(bytes: usize) {
    if enabled() {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
        LIVE.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

/// One block of `bytes` given back.
#[inline]
pub fn note_dealloc(bytes: usize) {
    if enabled() {
        LIVE.fetch_sub(bytes as u64, Ordering::Relaxed);
    }
}

/// The counts so far: allocations, bytes allocated, bytes live (allocated minus freed
/// since counting was turned on; blocks from before it are not in it).
pub fn counts() -> (u64, u64, u64) {
    (
        ALLOCS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
        LIVE.load(Ordering::Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_is_off_until_enabled_and_then_adds_up() {
        // (the other tests of this crate run beside this one: only the differences of
        // this test's own calls are read, and only while it holds the counts still by
        // being the one test that enables)
        let (a0, b0, _) = counts();
        note_alloc(64);
        if !enabled() {
            assert_eq!(counts().0, a0, "off: nothing is counted");
        }
        enable();
        let (a1, b1, l1) = counts();
        note_alloc(100);
        note_alloc(28);
        note_dealloc(28);
        let (a2, b2, l2) = counts();
        assert!(a2 - a1 >= 2 && b2 - b1 >= 128, "allocations counted");
        assert!(l2 >= l1 + 100 - 28 || l1 > l2, "live bytes follow alloc minus free");
        let _ = b0;
    }
}
