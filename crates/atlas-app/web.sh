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
# raw, 15% bigger brotli). --opt keeps wasm-opt -Oz only when it shrinks the brotli size; on this
# app it cuts raw bytes 11% but grows brotli ~2.5%, so the unoptimized module usually wins.
# esbuild on PATH (mise.toml) minifies app.js and its snippets.
# --opt runs wasm-opt -Oz and keeps it only if the transfer shrinks; skip it where wasm-opt is absent.
mode=(--size)
command -v wasm-opt >/dev/null && mode+=(--opt)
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
# Hand-made static files (fonts, icons, manifest, about) go in as they are.
cp -R static/. "$dist/"
# The 3D world: its tiles, and the shell page at /3d/ so the app opens there.
rm -rf "$dist/3d" && cp -R data/world/3d "$dist/3d"
cargo gc run -q -p atlas-app --bin atlas-shell -- --dist "$dist" ${shell[@]+"${shell[@]}"}
# /3d/ asks for the manifest and the whole-island pack while the app's wasm downloads.
python3 - "$dist" <<'PY'
import json, sys
dist = sys.argv[1]
root = json.load(open(f"{dist}/3d/world.json"))["packs"]["root"]
page = open(f"{dist}/index.html").read()
hints = ('<link rel="preload" href="/3d/world.json" as="fetch" crossorigin>'
         f'<link rel="preload" href="/3d/k/root.{root}.bin" as="fetch" crossorigin fetchpriority="low">')
open(f"{dist}/3d/index.html", "w").write(page.replace("</head>", hints + "</head>", 1))
PY
