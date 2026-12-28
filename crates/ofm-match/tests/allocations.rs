//! Playing a match allocates nothing: everything is set aside in `Engine::new`.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use common::{fixture, rules};
use ofm_match::{Engine, TieInput};
use ofm_rules::Tie;

struct Counting;

static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// The only test of this binary: another one running beside it would be counted too.
#[test]
fn a_match_allocates_nothing() {
    let rules = rules();
    let inputs: Vec<_> = (0..200)
        .map(|seed| {
            let mut input = fixture(&rules, seed, 130, 130);
            input.tie = Some(TieInput {
                rule: Tie::ExtraTimeThenPenalties,
                before: (0, 0),
            });
            input
        })
        .collect();
    let mut engine = Engine::new(&rules.matches);
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let mut events = 0;
    for input in &inputs {
        events += engine.play(input).events().len();
    }
    let made = ALLOCATIONS.load(Ordering::Relaxed) - before;
    assert_eq!(made, 0);
    assert!(events > 100_000);
}
