#!/usr/bin/env bash
# Differential harness scaffold against the frozen Go duckparq baseline.
#
# Usage:
#   BASELINE_URL=http://127.0.0.1:18080 PANDION_URL=http://127.0.0.1:8080 \
#     scripts/diff-baseline.sh
#
# Sends the same OTLP/JSON payloads to both servers, then compares normalized
# query responses. Query endpoints/contracts are filled in as P6-003 lands;
# until then this script verifies the frozen baseline metadata and posts
# smoke payloads to both servers (failing on transport errors).
set -euo pipefail
cd "$(dirname "$0")/.."

baseline=baseline/go-baseline.json
if [[ ! -f "$baseline" ]]; then
  echo "missing $baseline" >&2
  exit 1
fi
python3 - "$baseline" <<'PY'
import json, sys
data = json.load(open(sys.argv[1]))
assert data["commit"] and data["binary_sha256"], "incomplete baseline metadata"
print(f"baseline commit={data['commit']} sha256={data['binary_sha256'][:12]}…")
PY

: "${BASELINE_URL:?set BASELINE_URL}"
: "${PANDION_URL:?set PANDION_URL}"

payload='{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"diff-oracle"}}]},"scopeSpans":[{"spans":[{"traceId":"0102030405060708090a0b0c0d0e0f10","spanId":"0102030405060708","name":"diff-span","startTimeUnixNano":"1700000000000000000","endTimeUnixNano":"1700000000001000000"}]}]}]}'

post() {
  local url="$1"
  local code
  code=$(curl -sS -o /tmp/opencode/diff-response.json -w '%{http_code}' \
    -H 'Content-Type: application/json' --data "$payload" "$url/v1/traces")
  echo "$code"
}

base_code=$(post "$BASELINE_URL")
pandion_code=$(post "$PANDION_URL")
echo "ingest status baseline=$base_code pandion=$pandion_code"

if [[ "$base_code" != "$pandion_code" ]]; then
  echo "differential failure: ingest status mismatch" >&2
  exit 1
fi
echo "diff-baseline: smoke ingest parity ok (query replay pending P6-003)"
