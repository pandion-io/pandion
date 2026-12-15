//! Pure OTLP parser: bytes -> canonical `anas-core` Arrow batches.
//!
//! Boundaries (see `docs/PARSING.md`):
//! - No networking, runtime (`await`), auth, storage, or configuration.
//! - Accepts bounded raw payload bytes/chunks supplied by `anas-ingest`.
//! - Writing directly into pooled Arrow builders; no OTLP protocol types escape
//!   this crate.
//!
//! Planned dependencies (not yet wired): `anas-core`, `prost`, `arrow-*`.
