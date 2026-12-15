//! Workspace-level test harness for Pandion.
//!
//! Owns integration tooling that must not ship in the server binary:
//! allocation probes, deterministic OTLP/Datadog load generation, soak
//! sampling, and parse benchmarks.

#![forbid(unsafe_code)]

pub mod bench;
pub mod load;
pub mod soak;
