//! Query layer for `pandion`.
//!
//! Responsibilities (see `docs/STORAGE.md`, `docs/MEMORY.md`):
//! - Engine adapter (DuckDB/DuckLake initially; alternative TBD) on fixed
//!   dedicated threads with hard memory limit and temp spill.
//! - Concurrency semaphore, cancellation, timeouts, and streaming batch results.
//! - No unbounded result collection or unbounded query concurrency.
//!
//! Planned dependencies (not yet wired): `pandion-core`, `pandion-storage` contracts,
//! `arrow-*`, query engine crate (TBD in `docs/OPEN_QUESTIONS.md`).
