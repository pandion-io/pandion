# Pandion parser fuzz targets

Two libFuzzer targets cover every parser entry point:

- `otlp`: signal × OTLP wire format (protobuf / JSON) via `pandion-parse-otlp::parse`.
- `datadog`: signal × format (JSON / MsgPack) × compression (none / gzip / deflate)
  via `pandion-parse-datadog::parse_*`.

Run with a memory cap (matches REL-04 resource gate):

```bash
ulimit -v 1048576
cargo +nightly fuzz run otlp -- -max_total_time=3600
cargo +nightly fuzz run datadog -- -max_total_time=3600
```

Seed corpora live under `fuzz/corpus/<target>/` (create from the parser tests'
golden payloads; any bytes are valid fuzz input). CI/nightly should run both
targets with `-max_total_time` and treat crashes/OOM as release blockers.
