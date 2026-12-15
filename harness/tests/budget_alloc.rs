//! Allocation probe for the budget path.
//!
//! This test binary installs the counting allocator from the perf-lint tool
//! submodule. It contains exactly one test so no other test allocates
//! concurrently while the measurement window is open.

#[global_allocator]
static GLOBAL: alloc_probe::CountingAlloc = alloc_probe::CountingAlloc;

use pandion_core::{BudgetLedger, MemoryProfile, Stage};

#[test]
fn budget_operations_do_not_allocate() {
    let ledger = BudgetLedger::for_profile(MemoryProfile::Standard);

    // Warm up lazy state (none expected, but keep the window clean).
    drop(ledger.acquire(Stage::Ingest, 64));
    drop(ledger.acquire(Stage::Query, 128));

    let before = alloc_probe::stats();
    for _ in 0..10_000 {
        let permit = ledger.acquire(Stage::Ingest, 4096).expect("permit");
        assert_eq!(permit.bytes(), 4096);
        drop(permit);
    }
    let delta = alloc_probe::stats().delta_since(&before);

    assert_eq!(delta.alloc_count, 0, "budget path allocated: {delta:?}");
    assert_eq!(delta.realloc_count, 0, "budget path reallocated: {delta:?}");
    assert_eq!(delta.live_bytes, 0, "budget path leaked: {delta:?}");
    assert_eq!(ledger.total_used(), 0);
}
