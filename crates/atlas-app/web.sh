#!/usr/bin/env bash
# Builds the web app into dist/: the wasm app (dist/app), the shell page (dist/index.html), the
# static/ files, the data bundle and basemap (dist/data, built when missing) and the 3D world
# (dist/3d, copied from data/world/3d). Run from the repository root.
#
# The shell step (atlas-shell) names what the page loads by content hash (app.<hash>.js,
# app_bg.<hash>.wasm, data/atlas.<hash>.bin, data/basemap.<hash>.bin), all cached for good, and
# writes brotli-11 twins (<file>.br) of the wasm and the data packs that the Worker serves as is.
# Brotli 11 takes a few minutes on the first build; unchanged files keep their twins.
#
#   crates/atlas-app/web.sh            release build, size preset
#   crates/atlas-app/web.sh --dev      fast unoptimized build, no brotli twins
#   crates/atlas-app/web.sh --data     rebuild atlas.bin and basemap.bin too
set -euo pipefail

dist=dist
# --size: opt-level z, fat LTO, one codegen unit, panic=abort (opt-level s measured 21% bigger
# raw, 15% bigger brotli). esbuild on PATH (mise.toml) minifies app.js and its snippets.
# --opt-level none: every wasm-opt -O level shrinks raw bytes but grows the brotli transfer on
# this app (-Oz +2.5%, -Os +2.2%, -O3 +2.5%), so web-build.sh skips them; `shrink_wasm` below
# runs the passes that do shrink it.
mode=(--size --opt-level none)
data=0
shell=()
for arg in "$@"; do
  case $arg in
    --dev) mode=(--dev); shell=(--no-compress) ;;
    --data) data=1 ;;
    *) echo "unknown option $arg" >&2; exit 2 ;;
  esac
done

rune=$(cargo metadata --format-version 1 | python3 -c 'import json,sys; m=json.load(sys.stdin); print(next(p["manifest_path"] for p in m["packages"] if p["name"]=="rune"))')
rune_root=$(cd "$(dirname "$rune")/../.." && pwd)

mkdir -p "$dist/data"
if [[ $data == 1 || ! -f $dist/data/atlas.bin ]]; then
  cargo gc run --release -p atlas-core --bin bundle -- --data data --out "$dist/data"
fi
if [[ $data == 1 || ! -f $dist/data/basemap.bin ]]; then
  cargo gc run --release -p atlas-map --features build --bin atlas-map-basemap -- --geojson data/basemap --out "$dist/data/basemap.bin"
fi

bash "$rune_root/scripts/web-build.sh" atlas-app "${mode[@]}" --out "$dist/app"

# Binaryen's duplicate-function elimination, run to a fixed point (--shrink-level 1 lifts its
# one-round limit), folds the identical bodies that generics leave behind, and --reorder-locals
# lays the locals out as brotli likes; together they cut the brotli-11 wasm by 2% (90 KB). They are
# the only passes measured to shrink it here. wasm-opt reads the wasm features from the module's
# target_features section. On failure the module ships as built. assets.json keeps the wasm's new
# size and hash.
shrink_wasm() {
  local wasm=$dist/app/app_bg.wasm
  if ! wasm-opt --shrink-level 1 --duplicate-function-elimination --reorder-locals "$wasm" -o "$wasm.shrunk"; then
    rm -f "$wasm.shrunk"
    echo "warning: wasm-opt failed; app_bg.wasm ships unshrunk" >&2
    return
  fi
  mv -f "$wasm.shrunk" "$wasm"
  python3 - "$dist/app" <<'PY'
import hashlib, json, os, sys
root = sys.argv[1]
path = os.path.join(root, "assets.json")
manifest = json.load(open(path))
wasm = open(os.path.join(root, "app_bg.wasm"), "rb").read()
for entry in manifest["files"]:
    if entry["path"] == "app_bg.wasm":
        entry["bytes"], entry["sha256"] = len(wasm), hashlib.sha256(wasm).hexdigest()
json.dump(manifest, open(path, "w"), indent=2)
PY
}
if [[ ${mode[0]} == --size ]] && command -v wasm-opt >/dev/null; then
  shrink_wasm
fi
# Hand-made static files (fonts, icons, manifest, about) go in as they are.
cp -R static/. "$dist/"
# The 3D world: its tiles (atlas-shell writes its page, /3d/).
rm -rf "$dist/3d" && cp -R data/world/3d "$dist/3d"
# atlas-shell writes the map's page (index.html) and the world's (3d/index.html).
cargo gc run -q -p atlas-app --bin atlas-shell -- --dist "$dist" ${shell[@]+"${shell[@]}"}
