#!/usr/bin/env bash
# Fails when the built Worker (crates/atlas-worker/build) nears Cloudflare's size limit.
# The limit is on the uncompressed upload, 64 MiB on every plan; there is no longer a
# compressed limit (see README, "Size"). gzip is printed for reference only.
set -euo pipefail
build="$(dirname "$0")/build"
limit=${ATLAS_WORKER_MAX_BYTES:-$((60 * 1024 * 1024))}
[[ -d $build ]] || { echo "size-check: no $build; build the Worker first" >&2; exit 1; }
raw=$(find "$build" -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.mjs' \) -exec cat {} + | wc -c | tr -d ' ')
gz=$(find "$build" -type f -name '*.wasm' -exec cat {} + | gzip -9 | wc -c | tr -d ' ')
echo "Worker: $raw bytes uncompressed (limit $limit), wasm $gz bytes gzipped"
if ((raw > limit)); then
  echo "size-check: the Worker is $raw bytes, over $limit; Cloudflare refuses Workers over 64 MiB uncompressed." >&2
  echo "Move data out of the embedded bundle (crates/atlas-worker/README.md, Size)." >&2
  exit 1
fi
