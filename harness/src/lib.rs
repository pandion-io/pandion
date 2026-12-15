//! Workspace-level test harness crate.
//!
//! It owns integration tests that need to link several Pandion crates plus
//! dev-only tooling from `tools/rust-perf-lint` (allocation probes, layout
//! guards). It is not shipped and not published.

#![forbid(unsafe_code)]
