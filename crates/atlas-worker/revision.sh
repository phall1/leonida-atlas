#!/usr/bin/env bash
# The Worker's code revision for ETags (ATLAS_WORKER_REVISION): the commit, plus a
# hash of every source the Worker compiles, so an uncommitted change changes it too.
set -euo pipefail
cd "$(dirname "$0")/../.."
sources=$(
  git ls-files -z --cached --others --exclude-standard \
    Cargo.toml Cargo.lock crates/atlas-core crates/atlas-site crates/atlas-worker |
    while IFS= read -r -d '' file; do [[ -f $file ]] && shasum -a 256 "$file"; done |
    shasum -a 256 | cut -c1-12
)
echo "$(git describe --always --dirty)-$sources"
