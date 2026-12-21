# atlas-map

The 2D map of Leonida for Rune: a wgpu renderer with a pure camera, picking, clustering and
label placement. It replaces `src/web/engine/` (index.ts, gl.ts, labels.ts), `src/web/Map.ts`
and `src/web/mapStyle.ts`, and keeps their camera limits, zoom behaviour, tiers, label
priority, clustering and selection rings. The crate has no `atlas-core` dependency. The app
builds a `MapScene` from its own data.

## Use

```rust
// State: keep a MapModel.
state.map = MapModel::default();
state.map.set_basemap(Arc::new(Basemap::from_bytes(&bytes)?)); // fits the island once
state.map.scene.points = points.into();       // Arc<[MapPoint]>: id, x, y, color, layer, priority, label
state.map.scene.regions = regions.into();     // area names
state.map.scene.markers = results.into();     // search results (discs, clusters)
state.map.scene.routes = vec![MapLine::route(path)].into(); // Arc<[MapLine]>: [x, y] points, own paint or the palette's route
state.map.scene.selected = Some(id);
state.map.scene.palette = MapPalette::night(); // or ::day()

// View: the map element, with its gesture handlers.
map_view(&s.map, MARK, |s: &mut State| &mut s.map)

// Poll, every frame: step flights and flings, then read taps and hovers.
fn poll(s: &mut State, now: f64, _: &mut Tx) -> bool {
    let moving = s.map.step(now);
    for e in s.map.take_events() { /* MapEvent::Tap { hit, .. }, Hover(..), MoveEnd */ }
    moving
}

// Compositor: MapCompositor::new(MARK, |s: &State| &s.map) when the map is the only GPU
// piece. Otherwise, in your own Compositor::render, call encode_map(&mut renderer, f, MARK, ..)
// before Rune's pass, then renderer.paint(device, pass, site) for site.mark == MARK inside
// f.ui.draw_with. Call renderer.release() from release_gpu.
```

Camera commands: `jump`, `fly_to`, `fit`, `zoom_by`, `set_bearing`, `set_pitch`. Flights take
the van Wijk and Nuij path (`camera::FlyPath`: back out, cross, come in) and last
`length / 1.6` seconds, at least the time asked and at most 2.5 times it. Every animation is
time-based, so it lands in the same place at 60, 120 or 144 Hz; Rune paces frames at the
display's rate unless the app sets `App::ambient_fps`. Set `MapModel::reduce_motion` from
`Cx::is_reduced_motion`: flights then land at once and nothing coasts. Gestures, which
the view already wires up:

- drag pans, and a throw coasts on (velocity measured over the last 100 ms, decaying 0.998/ms);
- right-drag, or ctrl/shift-drag, turns (bearing and pitch);
- the wheel zooms about the pointer, gliding to a target each notch moves (a trackpad's pixel
  steps land within a couple of frames);
- a touchscreen's two-finger scroll pans, and coasts;
- a pinch (`on_magnify`) zooms about the fingers' centre and moves with it, and coasts;
- a two-finger rotate turns, and coasts;
- a double click zooms in, gliding;
- a tap picks the nearest point within 6 px (14 px on touch), and a tap on a disc zooms into it.

## Rendering

`MapRenderer::encode` draws the frame into its own 4× MSAA `Rgba8UnormSrgb` texture during
`Compositor::render`. `paint` then blits that texture into the effect slot inside Rune's pass,
using a viewport and a uv uniform (browsers have no push constants). Every GPU resource is
rebuilt when `f.device_key()` changes.

Geometry is uploaded once per `Arc`, and each frame writes only uniforms and a few small
buffers. A frame is about 30 draws (two more per route), with a depth buffer only the buildings
write:

- water: abyss, open water and shallows from the shore field's three bands, a glow at the
  shoreline;
- land, then the four landcover classes, each with a procedural texture (paving, canopy, sand
  ripples, marsh) and lit by the hillshade (`MapPalette::relief`);
- the coast, paths and tracks;
- each road class, least important first: its casing, then its fill. Widths come from the zoom
  (`style.rs`): at the street view a road is about its real width. `style::road_strength`
  mutes a class toward the land where it would be noise (main roads below zoom 14, streets
  below 15.5), and the major-road glow fades out by the street's view;
- bridges and overpasses, from zoom 12.8: a soft shadow cast to the south-east (none under
  tracks), a casing, then the road again (on the ground plane, so under the buildings);
- buildings, from zoom 15 (`style::building_fade`): roofs and an outline seen from above, and
  walls extruded to their recorded height as the map tilts (`style::building_rise`), in the
  roof's colour with a light side shading from the north-west;
- each route's casing, then its fill (above the roads, below the places);
- the places, in two instanced draws (dots, then blips over them). `places.rs` decides each
  place's mark on the CPU with screen-space collision, as the labels do: the selection and
  results first, then by tier and the layer list's order, a blip that showed last frame ahead
  of newcomers. A place that wins room is a glyph blip (a plate, a thin rim in the category's
  tone and the category's line glyph from an atlas built from `MapScene::glyphs` with
  `rune::text::icon_coverage_scaled`); one that loses it is a small dot where a dot fits, else
  nothing. A grid on the ground caps the blips per 180 px square; tilted, each place is judged
  at its own zoom and fades out toward the horizon (`places::HORIZON`). Marks fade in and out
  over 180 ms (`PlaceFades`); a blip turning into a dot fades out, then in;
- result, disc and ring marks. `gpu/motion.rs` animates them: a cluster disc splitting flies
  its places out from it, places gathering fly into the new disc, a vanished disc shrinks away,
  and the selection settles in and pulses in the signal colour for a few seconds.

Lines are instanced segments, widened in screen space with round caps, AA, soft edges (shadows)
and dashes. A route uses the same line pipeline with its own segment buffer (uploaded once per
`Arc`): `style::ROUTE` keeps it wider than a major road at every zoom, and its casing is 3 px
wider. `MapScene::route_bounds` gives the box to frame with `MapModel::fit`. Places fade in by
tier in the shader. The water uses a blurred land-mask "shore field" (`shore.rs`), as `gl.ts`
does, but it is baked on the CPU once per basemap rather than on the GPU.

## Labels

Greedy placement in priority order, with memory:

1. Result labels; only the top result may overlap.
2. Area names, cities first, then by importance.
3. Place names, only for places drawn as blips (tilted, only the nearer ones): highlight tiers
   first, then the nearest to the centre, at most 60, and none when more than 1500 candidates
   are in view.

Every box is measured by Rune (`rune::text::measure`) in the face, size, weight and tracking it
is drawn in, plus its halo. Faces come from `MapScene::fonts` (`MapFonts`; the app fills it
from the theme's typography): city names in the display face, never in capitals; other areas,
places and results in the text face; neighbourhoods in small tracked capitals. The halo is a
`text_stroke` behind the fill.

`MapModel::labels` remembers what showed last frame (`LabelFades`): within a rank, a label that
showed is placed before newcomers, and a newcomer needs 3 px more clearance, so labels do not
take turns while the map pans. Labels fade in and out over 180 ms (`MapModel::step` advances
them), and a label on its way out follows the map. Each label's element is keyed by what it
names (`LabelKey`). The roads carry no names, so there are no street labels.

## Data

`basemap.bin` (format "LMAP" v2, described in `basemap.rs`; v1 files still read) is
pre-triangulated with earcut at build time:

```sh
cargo run -p atlas-map --features build --bin atlas-map-basemap -- \
  --geojson data/basemap --out basemap.bin [--world data/world/3d] [--sample data/atlas.json sample.bin]
```

From the 3D world's tiles (`--world`, `atlas-world`'s format) it adds only what they record:

- every building footprint with its height (deduplicated across levels; roofs are cut with
  earcut when the file loads, not stored);
- bridges and overpasses (`build::lifted_runs`): stretches of the level-2 roads that rise more
  than 4 m above the highest ground within 12 m and stay above 1.5 m (hysteresis; stretches
  under 24 m apart join), kept only when over water or over another road and at least 30 m
  long, or as a viaduct at least 160 m long and 12 m high, so pits in the fitted terrain never
  paint a bridge. Each takes the basemap class of the road it carries;
- a hillshade of the terrain at 24 m: a Gaussian-blurred DEM, Sobel normals and a
  multidirectional light (north-west strongest), gentle slopes drawn flat, one byte a cell.
  The map shows it at 55% over the island and in full from a district's view
  (`style::relief_strength`); landcover textures come in from zoom 12.

Points are stored as steps from the point before, which compress about a fifth smaller.

`sample.bin` holds every place and area name from `atlas.json` for the demo, with tiers and
tones as `scripts/build-world.ts` sets them.

## Palette

`MapPalette::night()` and `::day()` copy the map colours from `src/theme/themes/*.json`. Roads
are flattened over the land. Replace them with `atlas-theme` once it exists.

## Demo, tests, checks

```sh
bash <rune>/scripts/web-build.sh atlas-map --example map_demo --out <dir>   # then put basemap.bin and sample.bin in <dir>
#   and the faces in <dir>/fonts (cp static/fonts/*.woff2)
#   query parameters: ?at=x,y,zoom,bearing,pitch  &results=<layer>  &sel=<id>  &bench=1  &theme=day
cargo gc test -p atlas-map --features build                    # unit tests, plus a headless render
cargo gc test --release -p atlas-map --features build --test headless -- --nocapture   # frame times
cargo gc clippy -p atlas-map --all-targets --features build -- -D warnings
```

The headless test renders the real basemap and every place through `MapCompositor`, and
asserts that land and open water differ, then draws a route along the longest major road and
checks that its path is in the route colour. It writes `$TMPDIR/atlas-map-headless.png`,
`atlas-map-headless-route.png` and `atlas-map-headless-street.png`.
