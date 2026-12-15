//! Storage and catalog layer for `anas`.
//!
//! Responsibilities (see `docs/STORAGE.md`, `docs/MEMORY.md`):
//! - Streaming Arrow -> Parquet encoding with fixed row-group/buffer limits on a
//!   dedicated writer thread.
//! - Local disk or S3-compatible multipart upload with fixed in-flight limits.
//! - Single-threaded catalog commits and daily partition layout.
//!
//! Planned dependencies (not yet wired): `anas-core`, `arrow-*`, `parquet`,
//! `zstd`, S3 client/signing crates (selected per runtime constraints).
