# atlas-world

The Leonida Atlas 3D world on Rune. It replaces the three.js world in `src/world/*`.

- **What it draws:** only recorded data. Terrain with distance-field shading (sand, scrub, forest, wetland, city ground, rock), the sea and lakes, roads with markings and street lights along them, recorded buildings (facades by kind, flat roofs behind parapets), and trees only inside recorded vegetation cover. There is no simulated traffic, and no invented footprint, height or landmark.
- **How it lights:** a physically based atmosphere (Hillaire 2020: transmittance, multiple-scattering and sky-view tables, with the Earth's shadow at twilight), aerial perspective, three cascaded shadow maps, GGX materials, and water with Fresnel sky reflection, sun glint, waves, foam and depth colour. `sky.holo` still drives the time of day, exposure, aerosol and lit windows.
- **Where it draws:** offscreen into a 4× MSAA HDR colour target and a reversed-Z depth target. Then come half-resolution ambient occlusion and bloom. Last, it paints the result into an `El::effect` slot inside Rune's own pass, with AgX tone mapping and a camera white balance.
- **Recorded data only:** nothing is invented. Footprints and heights come from the tiles. A building of unknown height stands one storey (its lower bound) and is drawn a little flatter. Windows and lights are rendering only.

## Use

```rust
use atlas_world::{WorldCompositor, WorldConfig, WorldControls, WorldHost, DOWNTOWN};

struct State { world: WorldControls }
impl WorldHost for State { fn world(&mut self) -> &mut WorldControls { &mut self.world } }

let world = WorldCompositor::new(WorldConfig { base: "/3d".into(), mark: 0x3D, ..Default::default() }, Default::default());
let controls = WorldControls::from_hash(&hash, DOWNTOWN, 18.2, world.renderer.ground());
// view: rune::effect(0x3D).pointer_buttons([PointerButton::Secondary])
//   .on_drag(|s, d, tx| s.world.on_drag(d, tx.button() == PointerButton::Secondary))
//   .on_wheel(|s, e, _| s.world.on_wheel(&e)) .on_magnify(..) .on_rotate(..)
// and on a focused ancestor: .on_key(|s, e, _| s.world.on_key(e)) .on_key_up(..)
```

`examples/world_demo.rs` is the complete version.

An app that has its own compositor can call the renderer directly:

1. Call `WorldRenderer::prepare(f, &view, hours)` before `f.ui.draw_with`.
2. Inside `draw_with`, call `WorldRenderer::paint(device, queue, pass, site)` from its hook.

## Data

The renderer reads the world build's output (`pipeline/world/build.ts`, served from `data/world/3d`), relative to `WorldConfig::base`:

| File | What it is |
| --- | --- |
| `{base}/world.json` | The manifest: which tiles exist, the hash of each pack, regions, height range. Revalidated on every visit. |
| `{base}/k/root.{hash}.bin` | The 20 level-0 tiles in one gzipped pack: the whole island for the first frame. |
| `{base}/k/{L}-{c}_{r}.{hash}.bin` | The children of tile `L/c_r` in one gzipped pack (a tile refines only once all four are in). Named by their hash, so cached for good. |

Tiles are LWLD v4: grids as residuals from a gradient predictor, lines as zigzag varint deltas (lossless, about a third smaller gzipped than v3). Packs load by screen-space error, coarse to fine, in view first, six at a time; the browser inflates them with `DecompressionStream` as they stream in. Decoded tiles mesh one step (terrain, roads, buildings, trees, upload) at a time within `WorldConfig::budget_ms` a frame, only while the walk still wants them. `Prefetch` warms the HTTP cache from the 2D map at rest, so switching to 3D reads from disk.

In the browser, `base` is a URL prefix. Natively, it is a directory.

## Pieces

| Module | What it does |
| --- | --- |
| `format`, `inflate` | Tile and pack decoder (and encoder, for tests); `read_world` reads a whole world natively. Gzip goes through `miniz_oxide` natively and where the browser has no `DecompressionStream`. |
| `stream`, `fetch`, `prefetch` | Quadtree selection, the port of `World.ts`. Packs load by screen-space error and the least recently drawn tiles are evicted. `Prefetch` warms the cache from the 2D map. |
| `mesh` | Terrain grids with skirts, road ribbons with decks and pillars, and extruded footprints with parapets and inset roofs. |
| `trees` | Trees placed deterministically inside recorded vegetation cover, clear of roads and footprints, with near and far shapes. The cover class sets density and species: sparse palms and shade trees in town, scattered palms on the coast, broadleaf wood with clearings inland, cypress domes beside the marsh. |
| `shadow` | Cascade splits and stable, texel-snapped light matrices. |
| `gpu`, `renderer`, `shaders/` | Atmosphere tables, shadows, the forward pass, AO, bloom and paint. Each scene shader is `globals` + `atmosphere` + `lighting` + its own body. |
| `sky`, `sky.holo` | Time of day as a HoloRune program, the port of `sun.ts` (regenerate it with `python3 tools/gen_sky.py sky.holo`). Its input is `hours`. Its outputs are the light and sun directions, the light, sky and ambient colours, exposure, aerosol, and the share of windows lit. |
| `camera`, `controls` | The orbit and drone (V) camera as pure functions, the port of `camera.ts` and `controls.ts`. `camera::lens` widens and shifts the view on portrait screens so a phone is not half sky. `controls` also holds the slot's gesture handlers. |
| `handoff` | `/3d/#x,z,distance,heading,pitch,hours` ↔ `/?at=x,y,zoom,bearing,pitch`. |
| `labels` | Region label placement (`declutter`) and the building card's height wording. |
| `pick` | Which building a pointer ray meets. |

## Check

```sh
cargo gc test -p atlas-world          # includes tests/headless.rs: a real frame, sky over ground, day and night
cargo gc run --release -p atlas-world --example tile_costs   # CPU per mesh step, per level and worst tiles
cargo gc clippy -p atlas-world --all-targets -- -D warnings
bash <rune>/scripts/web-build.sh atlas-world --example world_demo --out <dir>   # then link data/world/3d to <dir>/3d
echo "skyline 2900 1500 2400 0.7 1.13 18.2" | cargo run --release -p atlas-world --example world_shots -- <out-dir> 2560 1440
```

`world_shots` renders real tiles offscreen and prints GPU and CPU frame times per view. The native Metal compiler accepts WGSL that browsers reject (for example `fwidth` in non-uniform control flow), so check shader changes in Chrome too.
