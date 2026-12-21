# atlas-world

The Leonida Atlas 3D world on Rune. It replaces the three.js world in `src/world/*`.

- **What it draws:** terrain with distance-field shading (sand, scrub, forest, wetland, city ground, rock), the sea and lakes, roads with traffic and street lights, and recorded buildings. It also draws the sky, the sun, haze, and the city's lights at night.
- **Where it draws:** offscreen into an HDR colour target and a reversed-Z depth target. It then paints the result into an `El::effect` slot inside Rune's own pass, with ACES tone mapping.
- **Recorded data only:** nothing is invented. Footprints and heights come from the tiles. A building of unknown height stands one storey (its lower bound) and is drawn a little flatter. Windows and lights are rendering only.

## Use

```rust
use atlas_world::{WorldCompositor, WorldConfig, WorldControls, WorldHost, DOWNTOWN};

struct State { world: WorldControls }
impl WorldHost for State { fn world(&mut self) -> &mut WorldControls { &mut self.world } }

let world = WorldCompositor::new(WorldConfig { base: "/3d".into(), mark: 0x3D, ..Default::default() }, Default::default());
let controls = WorldControls::from_hash(&hash, DOWNTOWN, 18.7, world.renderer.ground());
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
| `{base}/world.json` | The manifest: which tiles exist, regions, height range. |
| `{base}/t/{level}/{col}_{row}.bin` | One LWLD v3 tile, gzipped. Levels 0 to 3, nearest first, six at a time. |

In the browser, `base` is a URL prefix. Natively, it is a directory.

## Pieces

| Module | What it does |
| --- | --- |
| `format`, `inflate` | Tile decoder (and encoder, for tests). Gzip goes through `miniz_oxide`. |
| `stream`, `fetch` | Quadtree selection, the port of `World.ts`. Tiles load in priority order and the least recently drawn are evicted. |
| `mesh` | Terrain grids with skirts, road ribbons with decks and pillars, and extruded footprints. |
| `sky`, `sky.holo` | Time of day as a HoloRune program, the port of `sun.ts`. Its inputs are `hours`. Its outputs are the light and sun directions, the light, sky and ambient colours, and the window brightness. |
| `camera`, `controls` | The orbit and drone (V) camera as pure functions, the port of `camera.ts` and `controls.ts`. `controls` also holds the slot's gesture handlers. |
| `handoff` | `/3d/#x,z,distance,heading,pitch,hours` ↔ `/?at=x,y,zoom,bearing,pitch`. |
| `labels` | Region label placement (`declutter`) and the building card's height wording. |
| `pick` | Which building a pointer ray meets. |

## Check

```sh
cargo gc test -p atlas-world          # includes tests/headless.rs: a real frame, sky over ground, day and night
ATLAS_WORLD=data/world/3d cargo gc test -p atlas-world real_tiles_decode
cargo gc clippy -p atlas-world --all-targets -- -D warnings
bash <rune>/scripts/web-build.sh atlas-world --example world_demo --out <dir>   # then link data/world/3d to <dir>/3d
```
