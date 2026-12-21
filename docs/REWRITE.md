# Leonida Atlas on Rune: the rewrite

The whole product becomes static files and one stateless Worker.

- **Client:** one Rust/Rune wasm app on WebGPU (`crates/atlas-app`). It does the 2D map, the 3D world, search, sheets, filters and the planner. All queries run in the browser against a compact data bundle.
- **Agent surface:** a stateless Rust Worker (`crates/atlas-worker`, workers-rs) answers `/api/v1/*` and `/mcp` with the same query engine. It reads the bundle from the static assets (`env.ASSETS`). There is no Durable Object, no SQLite and no Alchemy. Everything else (HTML/Markdown pages, llms.txt, sitemaps, openapi.json, `/.well-known/*`, downloads) is prerendered at build time by `crates/atlas-site`.
- **Hosting:** `wrangler.jsonc` serves a static assets directory, and the Worker runs only for `/api/*` and `/mcp*` (`run_worker_first` limited to those paths). Static requests are free and unmetered. The Worker fits the free tier.
- **Data pipeline:** stays Bun/TypeScript under `pipeline/` (scrapers, knowledge, buildings, basemap, world tiles). It writes `data/`. Rust starts at `data/`. Outputs: `data/atlas.json`, `data/roads.json`, `data/basemap/*.geojson` + `meta.json`, `data/world/map/{lo,hi,ids}.*.bin` + `meta.json` (2D packs), and `data/world/3d/` (3D tiles, gitignored, made by `bun run world:build`). `bun run pipeline:check` validates it.

## Toolchain

- Rust 1.100.1 (`rust-toolchain.toml`, wasm32 target). Use `cargo gc build|test|clippy` (never `cargo install cargo-gc`).
- Rune is pinned in the root `Cargo.toml` (`[workspace.dependencies]`) at the `dev` rev. A local reference clone of that rev is at `/private/tmp/claude-501/s/972041106813/scratchpad/rune-ref` (read `WEB.md`, `crates/rune/README.md`, `examples/gpu-compute`, `examples/web-*`, `crates/rune-host/src/compose.rs`). The cargo checkout of the pinned rev is `~/.cargo/git/checkouts/rune-c9b805e9ed8a3730/07413d8`.
- HoloRune core (pure-Rust numeric program engine, wasm-safe): `holorune-core = { git = "https://github.com/phall1/holorune", rev = "3e6eed90b42bee3a61bc5f205fe48cb5f7da7ea1" }`, read-only reference at `/Users/phall/workspace/holorune` (`engine/README.md`). **Never modify the holorune repo.**
- Web build: `bash ~/.cargo/git/checkouts/rune-c9b805e9ed8a3730/07413d8/scripts/web-build.sh <package> --out <dir>` (wasm-bindgen 0.2.130 is installed and matches our lock).
- Browser check: `node /private/tmp/claude-501/s/972041106813/scratchpad/tools/shot.mjs <url> <out.png> [waitMs]` drives headless Chrome with WebGPU over CDP. It prints console output and exceptions and confirms a WebGPU adapter. Serve with `python3 -m http.server <port> -d <dir>` on a port in 8800–8899 (check `lsof -nP -i :PORT` first). **Never use 8787 or 8791.** Kill only the server PID you started.
- Native headless checks: Rune paints offscreen natively (`rune::render::{Gpu, Offscreen, Renderer}`, see the test in `examples/gpu-compute/src/main.rs`). Renderer crates prove themselves with PNG snapshots written outside the repo plus pixel assertions in tests.

## Crates (each lane owns exactly one; don't edit another lane's crate)

| Crate | Owns |
|---|---|
| `atlas-core` | Data model, bundle encode/decode, every query: search, suggest, nearby, place, entities (filters/sort/`where`/coverage), vehicles, weapons, wildlife, area, regions, route (road graph), types, catalog, overview, layer features, planner (plan, campaign, collectibles, tour). Pure Rust, no I/O, wasm-safe. A `bundle` bin turns `data/` into `dist/data/atlas.bin` (+ roads). |
| `atlas-theme` | Themes from `src/theme/themes/*.json` (move them into the crate), schema, tones, WCAG AA checks (port `test/theme.test.ts`, `test/tone-compat.test.ts`). Exposes Rune colours/tokens and the map/world palettes per theme. |
| `atlas-map` | The 2D map renderer as a Rune compositor piece: land, landcover, roads, paths, place points coloured by category tone, clustering for dense layers, labels, selection/highlight, pan/zoom/rotate/pitch camera, picking. Port of `src/web/engine/*`, `src/web/Map.ts`, `mapStyle.ts`. |
| `atlas-world` | The 3D world renderer: quadtree terrain tiles + distance-field shading, roads, buildings (recorded footprints only), sun/sky driven by a HoloRune `.holo` program (time of day as input), orbit + drone (V) cameras, labels/picking. Port of `src/world/*`, `src/web/world.json`. Reads the tile format in `src/world/format.ts`. |
| `atlas-app` | The product: Rune shell wiring theme + map + world + core. Search/find, place and entity sheets, layer/category filters, planner UI, theme switch, 2D↔3D hand-off and deep links (`/?at=x,y,zoom,bearing,pitch`, `/3d/#x,z,distance,heading,pitch,hours`), mobile and desktop layouts. Loads the bundle with `fetch`. |
| `atlas-worker` | workers-rs Worker: `/api/v1/*` (same paths, params and JSON shapes as today's `src/api/Api.ts`; `/api/v1` only grows), `/mcp` (streamable HTTP JSON-RPC; same 17 tools as `src/server/Tools.ts`), open CORS, `Accept: text/markdown` negotiation for API errors. Loads `atlas.bin` once per isolate from `env.ASSETS`. Free-plan size: under 3 MB gzipped. |
| `atlas-site` | Build-time prerender into `dist/`: HTML + Markdown for every entity, place, category and type (port `src/server/Pages.ts`, `Render.ts`, `Site.ts`), llms.txt, llms-full.txt, robots.txt, sitemaps, openapi.json, `/.well-known/*` (MCP server card, A2A agent card), downloads (`places.geojson`, ndjson, manifest), `_headers`. |

`pipeline/` (Bun) owns the data scripts. Everything under `src/`, `ios/`, `lab/`, `embed/`, `3d/`, `alchemy.run.ts`, and the server/web tests is deleted at the end once its behaviour lives in a crate.

## Interfaces

- **Renderer contract (map and world):** each crate exposes a renderer struct that (1) in `Compositor::render` encodes its frame into its own offscreen colour (+depth) texture sized to the slot in device pixels, before the UI pass, and (2) paints that texture into its effect slot from inside `f.ui.draw_with(...)` (the `examples/gpu-compute` pattern: an `effect(mark)` slot, `site.mark`, `site.instance.rect`, `site.origin`, `site.format`, `site.srgb_blend`). Recreate GPU resources on `f.device_key()` change. Input comes from Rune element handlers on the slot (drag, wheel, pinch, press), which call pure camera functions with unit tests. Each crate also ships a minimal standalone example app (a `[[example]]` or a `-demo` feature) that builds for the web, so it can be screenshotted on its own.
- **Data to renderers:** plain structs (`MapScene`/`WorldScene`) built by the app from `atlas-core` results. Renderer crates must not depend on `atlas-core`; they take their own input types. `atlas-map` and `atlas-world` may depend on `atlas-theme` for palettes.
- **Bundle:** `atlas_core::Atlas::from_bytes(&[u8]) -> Result<Atlas, _>`. The format is compact binary (`postcard` or similar, versioned). The app and the Worker decode the same bytes. Query functions take `&Atlas` plus a typed request struct and return serde-serialisable responses whose JSON matches today's API.

## Rules

- Every fact keeps `{key, value, status, source}`. Never invent a fact, footprint or height; unknown stays `unknown`.
- No colour literals in UI code: use `atlas-theme` tokens.
- Each lane validates with `cargo gc test -p <crate>` and `cargo gc clippy -p <crate> -- -D warnings`. A crate that runs in the browser must also build for `wasm32-unknown-unknown`. Port the relevant tests from `test/*.test.ts` (golden search queries in `test/search-queries.ts`, planner tests, world-controls tests).
- Keep functions small and readable (guard clauses, named helpers; no god functions).
- Commit to your worktree branch with scoped messages. Don't push. Don't edit the root `Cargo.toml` (add deps in your own crate's `Cargo.toml`) and don't hand-edit `Cargo.lock` conflicts; the integrator merges.
