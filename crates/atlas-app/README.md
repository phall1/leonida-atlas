# atlas-app

Leonida Atlas as one Rust app: Rune on WebGPU (WebGL2 fallback), every query answered in the
browser from `atlas.bin`. It replaces the TS web client (`src/web/`) and the 3D page
(`src/world/App.ts`).

- **Data.** The mount names the content-hashed bundle and basemap (`data-atlas`,
  `data-basemap`, written by `atlas-shell`); both are immutable, so a repeat visit reads them
  from the HTTP cache. The shell page starts the basemap with the wasm and the bundle the moment
  the wasm has arrived, and the app decodes the bundle after the map's first frame.
  `atlas_core::Atlas` answers search, suggest, nearby, places, entities, routes and the planner
  locally, on every keystroke.
- **Map and world.** `atlas-map` paints the 2D map and `atlas-world` the 3D world, each into its
  own effect slot, from one compositor (`compositor.rs`). The world's renderer starts the first
  time the 3D view opens. Both take their palettes from `atlas-theme` (`palette.rs`).
- **Theme.** Every colour, size and radius in the UI is an `atlas-theme` token. `?theme=`, then
  the saved choice, then the system's preference (`Theme::pick`); switching re-colours the map,
  the world and the panel.

## Routes

| URL | Opens |
| --- | --- |
| `/`, `/?at=x,y,zoom,bearing,pitch` | the map (at that camera) |
| `/3d/#x,z,distance,heading,pitch,hours` | the 3D world |
| `/places/<id>`, `/?place=<id>` | a place's card |
| `/<type>/<key>` (`/vehicles/thrax`) | an entity's card |
| `/?q=<words>` | search results |
| `/?intent=cars\|scores\|flamingos\|plan[&chapter=1-5]` | an answer |
| `/?list=<path>[&q=&f=&sort=&unknown=1&sel=<id>]` | a list with its text, filters (`key:min~max`, `key:yes`, `key:a\|b`, joined by `;`), sort (`-key` descends) and selection |
| `/?compare=<id>,<id>[,…]` | up to four records side by side |

Opening a card pushes history; Back and Forward reopen what the URL names. Keys: `/` searches,
Escape goes back (in 3D, back to the map), V flies the drone, ⌘K (Ctrl K) opens the command
palette, F opens a list's filters, and in a list Up/Down move between rows and C picks a row to
compare.

## Mounting

A page mounts the app with:

```html
<div id="atlas" data-route="/vehicles/thrax" data-atlas="/data/atlas.<hash>.bin" data-basemap="/data/basemap.<hash>.bin"></div>
<script type="module">import init from "/app/app.<hash>.js"; await init({ module_or_path: "/app/app_bg.<hash>.wasm" })</script>
```

`data-route` wins over the page's URL, so a prerendered record page can open the app at its own
record. Without `data-atlas` and `data-basemap` the app reads `/data/atlas.bin` and
`/data/basemap.bin`. `dist/index.html` (written by `atlas-shell`) is the reference: the meta,
Open Graph and agent links (`llms.txt`, `index.md`, the API), the preloads, a first paint in the
theme's colours with the island outlined where the map will frame it, and the loader that lifts
it once the map has drawn (`atlas-map` and Rune's `web.first.presented` marks).
`atlas-shell` also writes `dist/3d/index.html`, which preloads the world's manifest instead of
the basemap (the app fetches the basemap after the places there).

The page asks for a WebGPU adapter while the wasm downloads; with a hardware adapter the app
starts on the GPU (`RUNE_CPU_FIRST = "off"`), since the page is already the first paint. Once
the app is interactive and the page idle, the loader registers `/sw.js` (`src/bin/sw.js`), which
answers the next visit to `/` or `/3d/` from the page it kept, but only when every hashed file
that page names is still in the HTTP cache; otherwise the network answers and its page is kept.

`atlas-shell` also fingerprints the files: `app.js` and `app_bg.wasm` become `app.<hash>.js` and
`app_bg.<hash>.wasm`, the data packs get hashed copies beside their stable names, and the wasm
and the packs get brotli-11 twins (`<file>.br`) that the Worker serves as they are (brotli 11 is
25–30% smaller than the edge's on-the-fly compression).

## Build and serve

From the repository root:

```sh
crates/atlas-app/web.sh          # dist/: app (release, size preset), index.html, fonts, data, 3d
crates/atlas-app/web.sh --dev    # fast unoptimized build
crates/atlas-app/web.sh --data   # also rebuild atlas.bin and basemap.bin
python3 -m http.server 8800 -d dist   # any free port; not 8787 or 8791
```

`mise install` puts wasm-opt and esbuild on PATH; without esbuild the JS ships unminified
(~716 KB instead of ~330 KB raw). First load of `/` (brotli-11): the wasm ~4.07 MB, its JS
~85 KB, `atlas.bin` ~1.59 MB, `basemap.bin` ~0.43 MB. Rune's runtime is ~90% of the wasm; the
3D world's own code is under 1%, so it is not split out (`--split`).

`dist/3d` links to `data/world/3d` (`bun pipeline/world/build.ts`). A static server only serves
`/`; deep paths (`/vehicles/thrax`, `/3d/`) need the shell page as their fallback, which the
Worker does in production.

The tests drive the state natively against `dist/data/atlas.bin` when it has been built:

```sh
cargo gc test -p atlas-app
cargo gc clippy -p atlas-app --all-targets -- -D warnings
cargo gc build -p atlas-app --target wasm32-unknown-unknown
```

## Layout

| File | What |
| --- | --- |
| `lib.rs` | start: theme, first route, data loading, poll, keys, history |
| `model.rs` | the state and every action (tested natively) |
| `route.rs` | URLs in and out |
| `format.rs` | numbers, statuses, fact lines, rankings and planner values |
| `browse.rs` | the lists: kinds, filters, sorting, unknown handling, the URL codec (tested) |
| `lists.rs` | list, comparison, palette and hunt actions on the state (tested) |
| `command.rs` | the palette's actions and ranking (tested) |
| `fuzzy.rs` | typo-tolerant matching with highlight ranges (tested) |
| `sheet.rs` | the phone sheet's detents, projection and rubber band |
| `scene.rs`, `palette.rs` | the map's points and the theme's palettes for map and world |
| `ui/` | the view: side panel or sheet, cards, HUD; `list.rs` lists and filters, `compare.rs`, `palette.rs` |
| `compositor.rs` | the map and world painted under the UI |
| `platform.rs` | browser glue: storage, the mount's data attributes, fetch, share, timing marks |
| `bin/shell.rs`, `bin/sw.js` | writes `dist/index.html`, `dist/3d/index.html` and `dist/sw.js` |
