# Frozen Go baseline

- `go-baseline.json` records the frozen commit, binary size and SHA-256 of the
  Go `duckparq` reference binary used as differential oracle / performance
  baseline (P1-007).
- Rebuilds for comparison must use the same commit; any new baseline requires
  an ARCH-TODO note.
- `scripts/diff-baseline.sh` sends identical OTLP/JSON payloads to both servers
  and compares status; query-level normalization is extended with P6-003.
