//! Bounded pipeline for `pandion`.
//!
//! Responsibilities (see `docs/MEMORY.md`, `docs/DESIGN.md`):
//! - Fixed-capacity, byte-budgeted cross-stage queues (pool ownership handoff).
//! - Per-signal workers, batch splitting by bytes/record count, processors that
//!   only operate on canonical Arrow batches, and backpressure.
//! - No protocol types, no storage/query dependencies, no unbounded channels or
//!   per-message task spawning.
//!
//! Planned dependencies (not yet wired): `pandion-core`, `arrow-*`.
