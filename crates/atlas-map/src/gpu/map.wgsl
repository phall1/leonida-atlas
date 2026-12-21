// The map's own pipelines: water, filled land and cover, anti-aliased lines with round caps
// (roads, paths, the coast), place points and the per-frame marks (results, discs, rings).
// Positions are metres from the basemap's origin. Colours arrive linear and premultiplied
// (draws) or sRGB-encoded bytes (instances); the target is sRGB, so the GPU encodes on write.

struct Frame {
    vp: mat4x4<f32>,
    // Target size in device pixels.
    viewport: vec2<f32>,
    dpr: f32,
    zoom: f32,
    layers: u32,
    early: u32,
    dim: f32,
    // Eye-to-centre distance in CSS px (a place's own zoom when tilted).
    dist: f32,
    plate: vec4<f32>,
    edge: vec4<f32>,
    rim: vec4<f32>,
    shadow: vec4<f32>,
    selection: vec4<f32>,
    // The shore field's box: min x, min y, 1 / width, 1 / height.
    shore: vec4<f32>,
    // The relief's box, the same way.
    relief_box: vec4<f32>,
    // Relief strength, seconds (for nothing that must stay still), buildings' fade in, and how
    // far walls rise (0 straight down: footprints only; 1 pitched: full height).
    params: vec4<f32>,
    // Glyph atlas: columns, rows, and the CSS px per metre at the camera's zoom.
    glyphs: vec4<f32>,
}

struct Draw {
    color: vec4<f32>,
    extra: vec4<f32>,
    // Line width and dash period in device pixels.
    width: f32,
    dash: f32,
    // A line's offset on screen (device px): a bridge's shadow falls away from the light.
    offset: vec2<f32>,
    // Lines: x is the edge's softness in device px (1 is a crisp anti-aliased edge).
    more: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
// The land mask blurred three times: red narrow (the shoreline), green wide (the shallows),
// blue widest (the shelf, where the sea starts to deepen).
@group(0) @binding(1) var shore_field: texture_2d<f32>;
@group(0) @binding(2) var shore_sampler: sampler;
// The terrain's hillshade: 0.5 flat, brighter facing the light.
@group(0) @binding(3) var relief: texture_2d<f32>;
// Category glyphs, white coverage in a grid of square cells.
@group(0) @binding(4) var glyph_atlas: texture_2d<f32>;
@group(1) @binding(0) var<uniform> draw: Draw;

const TIER_ZOOM = array<f32, 4>(12.2, 12.6, 13.2, 14.4);
const ICON_ZOOM: f32 = 13.0;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Quad corner 0-3 of vertex 0-5 (two triangles).
fn quad_corner(i: u32) -> u32 {
    let corners = array<u32, 6>(0u, 1u, 2u, 1u, 3u, 2u);
    return corners[i % 6u];
}

fn offscreen() -> vec4<f32> {
    return vec4<f32>(2.0, 2.0, 2.0, 1.0);
}

// ---------------------------------------------------------------- water

struct WaterOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec2<f32>,
}

// A ground plane well past the island, so the sea reaches the horizon when tilted.
@vertex
fn water_vs(@builtin(vertex_index) vi: u32) -> WaterOut {
    let lo = frame.shore.xy - vec2<f32>(60000.0);
    let hi = frame.shore.xy + 1.0 / max(frame.shore.zw, vec2<f32>(1e-6)) + vec2<f32>(60000.0);
    let k = quad_corner(vi);
    let p = vec2<f32>(select(lo.x, hi.x, k % 2u == 1u), select(lo.y, hi.y, k >= 2u));
    return WaterOut(frame.vp * vec4<f32>(p, 0.0, 1.0), p);
}

// The sea (as gl.ts): deep offshore and darker toward the view's edges, lighter shallows near
// land and a glow along the shoreline. draw.extra is the water, draw.color the shallows,
// draw.more the shoreline (all sRGB) and draw.width the shoreline's strength.
@fragment
fn water_fs(in: WaterOut) -> @location(0) vec4<f32> {
    let st = (in.world - frame.shore.xy) * frame.shore.zw;
    let inside = all(st > vec2<f32>(0.0)) && all(st < vec2<f32>(1.0));
    let near = select(vec3<f32>(0.0), textureSampleLevel(shore_field, shore_sampler, st, 0.0).rgb, inside);
    // Depth by distance from the shore: the open sea a shade deeper than the theme's water,
    // the shelf at the water's own colour, the shallows toward the theme's shallows, and a
    // light along the shoreline. Smooth bands, no vignette.
    let abyss = draw.extra.rgb * 0.8;
    var c = mix(abyss, draw.extra.rgb, smoothstep(0.0, 0.7, near.b));
    c = mix(c, mix(draw.extra.rgb, draw.color.rgb, 0.65), smoothstep(0.02, 0.6, near.g) * 0.85);
    c += draw.more.rgb * smoothstep(0.04, 0.5, near.r) * draw.width;
    // A faint ripple at street zoom, fixed to the water.
    let ripple = noise(in.world * vec2<f32>(0.05, 0.12)) - 0.5;
    c *= 1.0 + ripple * 0.05 * smoothstep(14.0, 16.5, frame.zoom);
    return vec4<f32>(srgb_to_linear(c), 1.0);
}

// ---------------------------------------------------------------- fills

struct FillOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec2<f32>,
}

@vertex
fn fill_vs(@location(0) pos: vec2<f32>) -> FillOut {
    return FillOut(frame.vp * vec4<f32>(pos, 0.0, 1.0), pos);
}

// Value noise in 0..1, smooth between lattice points.
fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// How much a pattern of `size` metres can show at this zoom: none below 3 CSS px a feature
// (it would shimmer), all from 10.
fn visible(size: f32) -> f32 {
    return smoothstep(3.0, 10.0, size * frame.glyphs.z);
}

// A landcover's texture, a factor round 1: extra.x is the class (0 urban, 1 vegetation, 2 sand,
// 3 wetland; below 0 bare land), extra.y its strength.
fn texture_at(world: vec2<f32>, kind: f32) -> f32 {
    var t = 0.0;
    if kind > 0.5 && kind < 1.5 {
        // Canopy: clumps of trees, then single crowns.
        t = (noise(world / 140.0) - 0.5) * 0.45 * visible(140.0)
          + (noise(world / 26.0) - 0.5) * 0.35 * visible(26.0)
          + (noise(world / 8.0) - 0.5) * 0.25 * visible(8.0);
    } else if kind > 1.5 && kind < 2.5 {
        // Sand: long soft dunes and a fine grain.
        t = (noise(world * vec2<f32>(1.0 / 140.0, 1.0 / 55.0)) - 0.5) * 0.6 * visible(55.0)
          + (noise(world / 3.0) - 0.5) * 0.35 * visible(3.0);
    } else if kind > 2.5 {
        // Wetland: reed beds in streaks and open pools.
        t = (noise(world * vec2<f32>(1.0 / 40.0, 1.0 / 9.0)) - 0.5) * 0.9 * visible(9.0)
          + (noise(world / 60.0) - 0.5) * 0.6 * visible(60.0);
    } else if kind > -0.5 {
        // Urban: lots, faintly.
        t = (noise(world / 30.0) - 0.5) * 0.35 * visible(30.0);
    } else {
        t = (noise(world / 120.0) - 0.5) * 0.5 * visible(120.0);
    }
    // Over the whole island the textures would read as mottled blobs, not as ground: they
    // come in from a region's view.
    return 1.0 + t * draw.extra.y * smoothstep(12.0, 14.5, frame.zoom);
}

// The hillshade under a point, as a factor round 1.
fn relief_at(world: vec2<f32>) -> f32 {
    let st = (world - frame.relief_box.xy) * frame.relief_box.zw;
    if any(st < vec2<f32>(0.0)) || any(st > vec2<f32>(1.0)) {
        return 1.0;
    }
    let s = textureSampleLevel(relief, shore_sampler, st, 0.0).r - 0.5;
    return max(1.0 + s * 2.0 * frame.params.x, 0.0);
}

@fragment
fn fill_fs(in: FillOut) -> @location(0) vec4<f32> {
    let k = texture_at(in.world, draw.extra.x) * select(1.0, relief_at(in.world), draw.extra.z > 0.5);
    return vec4<f32>(draw.color.rgb * k, draw.color.a);
}

// ---------------------------------------------------------------- buildings

struct BuildingOut {
    @builtin(position) position: vec4<f32>,
    // 0 at the foot of a wall, 1 at the roof.
    @location(0) up: f32,
    // How much light a wall faces (1 for a roof).
    @location(1) light: f32,
}

// Footprints from above, extruded to their recorded heights as the map tilts. A vertex is its
// position, its height above the ground (metres, before `params.w`) and, on a wall, the wall's
// outward normal (zero on a roof).
@vertex
fn building_vs(@location(0) pos: vec2<f32>, @location(1) z: f32, @location(2) normal: vec2<f32>) -> BuildingOut {
    var out: BuildingOut;
    let rise = frame.params.w;
    out.position = frame.vp * vec4<f32>(pos, z * rise, 1.0);
    out.up = select(1.0, clamp(z / 12.0, 0.0, 1.0), dot(normal, normal) > 0.0);
    // Light from the north-west, as the relief.
    let lit = dot(normal, normalize(vec2<f32>(-1.0, 1.0)));
    out.light = select(1.0, 0.86 + 0.1 * lit, dot(normal, normal) > 0.0);
    return out;
}

// draw.color the roof, draw.extra the outline (both premultiplied, faded in). Walls are the
// roof's colour, a little shaded by the side they face: light extrusions, not dark slabs.
@fragment
fn building_fs(in: BuildingOut) -> @location(0) vec4<f32> {
    if in.light >= 1.0 {
        return draw.color;
    }
    // A touch darker toward the ground, where the street's shade is.
    let shade = in.light * (0.93 + 0.07 * in.up);
    return vec4<f32>(draw.color.rgb * shade, draw.color.a);
}

// ---------------------------------------------------------------- lines

struct LineOut {
    @builtin(position) position: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) a: vec2<f32>,
    @location(2) @interpolate(flat) b: vec2<f32>,
}

fn to_screen(c: vec4<f32>) -> vec2<f32> {
    return (c.xy / c.w * 0.5 + 0.5) * frame.viewport;
}

// One segment per instance, widened in screen space so its width is pixels at any zoom.
@vertex
fn line_vs(@builtin(vertex_index) vi: u32, @location(0) a: vec2<f32>, @location(1) b: vec2<f32>) -> LineOut {
    var out: LineOut;
    var ca = frame.vp * vec4<f32>(a, 0.0, 1.0);
    var cb = frame.vp * vec4<f32>(b, 0.0, 1.0);
    let eps = 0.5;
    if ca.w < eps && cb.w < eps {
        out.position = offscreen();
        return out;
    }
    if ca.w < eps { ca = mix(ca, cb, (eps - ca.w) / (cb.w - ca.w)); }
    if cb.w < eps { cb = mix(cb, ca, (eps - cb.w) / (ca.w - cb.w)); }
    let sa = to_screen(ca);
    let sb = to_screen(cb);
    let d = sb - sa;
    let len = length(d);
    let dir = select(vec2<f32>(1.0, 0.0), d / len, len > 1e-4);
    let nrm = vec2<f32>(-dir.y, dir.x);
    let r = draw.width * 0.5 + max(draw.more.x, 1.0);
    let corner = quad_corner(vi);
    let along = select(0.0, 1.0, corner >= 2u);
    let side = select(1.0, -1.0, corner == 0u || corner == 2u);
    let shift = vec2<f32>(draw.offset.x, -draw.offset.y);
    let p = mix(sa, sb, along) + dir * (along * 2.0 - 1.0) * r + nrm * side * r + shift;
    out.position = vec4<f32>(p / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.p = p;
    out.a = sa + shift;
    out.b = sb + shift;
    return out;
}

@fragment
fn line_fs(in: LineOut) -> @location(0) vec4<f32> {
    let ab = in.b - in.a;
    let l2 = dot(ab, ab);
    let t = select(0.0, clamp(dot(in.p - in.a, ab) / l2, 0.0, 1.0), l2 > 0.0);
    let dist = length(in.p - (in.a + ab * t));
    let soft = max(draw.more.x, 1.0);
    var a = clamp((draw.width * 0.5 - dist) / soft + 0.5, 0.0, 1.0);
    if draw.dash > 0.0 && fract(t * sqrt(l2) / draw.dash) > 0.55 {
        a = 0.0;
    }
    if a <= 0.0 {
        discard;
    }
    return draw.color * a;
}

// ---------------------------------------------------------------- places

struct PointOut {
    @builtin(position) position: vec4<f32>,
    // Offset from the centre in radii.
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    // Anti-aliasing width in radii.
    @location(3) aa: f32,
    @location(4) @interpolate(flat) icon: f32,
    // The glyph's cell in the atlas (top-left uv, size uv); size 0 for none.
    @location(5) @interpolate(flat) cell: vec4<f32>,
}

fn mix_clamped(a: f32, b: f32, t: f32) -> f32 {
    return mix(a, b, clamp(t, 0.0, 1.0));
}

// A place: a small dot of its tone, or a blip: a dark plate with a thin rim and the category's
// line glyph in its tone (DESIGN.md "Glyphs"). The CPU decides which (`places.rs`: collision,
// density, the horizon) and fades it. info is layer | tier << 8 | glyph << 16 (0xffff: none);
// state is the mark (bits 0-1: 0 none, 1 dot, 2 blip), bit 2 dims it, bits 8-15 its fade.
// draw.extra.x picks the pass: 0 the dots, 1 the blips over them.
@vertex
fn point_vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec2<f32>, @location(1) color: vec4<f32>,
            @location(2) info: u32, @location(3) state: u32) -> PointOut {
    var out: PointOut;
    let layer = info & 255u;
    let tier = (info >> 8u) & 255u;
    let glyph = info >> 16u;
    let mark = state & 3u;
    let icon = mark == 2u;
    var c = frame.vp * vec4<f32>(pos, 0.0, 1.0);
    if c.w < 0.5 || ((frame.layers >> layer) & 1u) == 0u || mark == 0u || icon != (draw.extra.x > 0.5) {
        out.position = offscreen();
        return out;
    }
    // Tilted, the far side of the map is further away: detail follows each place's own zoom,
    // and places fade out toward the horizon (`places::HORIZON`).
    let zoom = frame.zoom - log2(max(c.w / frame.dist, 0.05));
    let early = tier <= 1u && ((frame.early >> layer) & 1u) == 1u;
    let minz = select(TIER_ZOOM[min(tier, 3u)], 0.0, early);
    let fade = clamp((zoom - minz) / 0.7, 0.0, 1.0)
        * smoothstep(frame.zoom - 2.2, frame.zoom - 1.2, zoom)
        * f32((state >> 8u) & 255u) / 255.0;
    if fade <= 0.0 {
        out.position = offscreen();
        return out;
    }
    var r: f32;
    if tier == 0u {
        r = select(mix_clamped(2.6, 4.4, (zoom - 9.5) / 2.5), mix_clamped(7.5, 12.5, (zoom - ICON_ZOOM) / 3.5), icon);
    } else {
        r = select(mix_clamped(2.2, 3.6, (zoom - 12.6) / 3.0), mix_clamped(8.0, 11.0, (zoom - 15.6) / 2.5), icon);
    }
    let k = quad_corner(vi);
    let corner = vec2<f32>(select(1.0, -1.0, k % 2u == 0u), select(1.0, -1.0, k < 2u));
    // Room round the mark for its shadow.
    let pad = select(2.0, 4.0, icon);
    let span = (r + pad) * frame.dpr;
    c = vec4<f32>(c.xy + corner * span / frame.viewport * 2.0 * c.w, c.zw);
    out.position = c;
    out.uv = vec2<f32>(corner.x, -corner.y) * (r + pad) / r;
    out.aa = 1.0 / (r * frame.dpr);
    out.color = srgb_to_linear(color.rgb);
    // Detail dots stay low-contrast: a density, not a field of marks.
    let quiet = select(1.0, 0.7, !icon && tier > 0u);
    out.alpha = fade * quiet * select(1.0, 0.28, (state & 4u) == 4u) * frame.dim;
    out.icon = select(0.0, 1.0, icon);
    out.cell = vec4<f32>(0.0);
    let cols = u32(frame.glyphs.x);
    if icon && glyph != 0xffffu && cols > 0u {
        let size = vec2<f32>(1.0 / frame.glyphs.x, 1.0 / frame.glyphs.y);
        out.cell = vec4<f32>(vec2<f32>(f32(glyph % cols), f32(glyph / cols)) * size, size);
    }
    return out;
}

@fragment
fn point_fs(in: PointOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if in.icon > 0.5 {
        // A soft shadow under the plate, the plate, a thin rim of the tone, and the glyph.
        let shadow = (1.0 - smoothstep(0.75, 1.25, length(in.uv - vec2<f32>(0.0, 0.14)))) * 0.55;
        let disc = 1.0 - smoothstep(1.0 - in.aa, 1.0 + in.aa, d);
        let rim_w = max(1.3 * in.aa * 1.6, 0.11);
        let rim = smoothstep(1.0 - rim_w - in.aa, 1.0 - rim_w + in.aa, d);
        var fill = mix(frame.plate.rgb, in.color, rim * 0.9);
        if in.cell.z > 0.0 {
            // The glyph fills 62% of the plate.
            let g = in.uv / 1.24 + 0.5;
            if all(g >= vec2<f32>(0.0)) && all(g <= vec2<f32>(1.0)) {
                let cov = textureSampleLevel(glyph_atlas, shore_sampler, in.cell.xy + g * in.cell.zw, 0.0).r;
                fill = mix(fill, in.color, cov);
            }
        } else {
            let centre = 1.0 - smoothstep(0.34 - in.aa, 0.34 + in.aa, d);
            fill = mix(fill, in.color, centre);
        }
        let plate = vec4<f32>(fill, 1.0) * disc;
        let under = vec4<f32>(frame.shadow.rgb, 1.0) * shadow * (1.0 - disc);
        return (plate + under) * in.alpha;
    }
    // A small dot with an edge, so it reads on roads.
    let R = 0.92;
    let disc = 1.0 - smoothstep(R - in.aa, R + in.aa, d);
    let edge = smoothstep(R - 0.3 - in.aa, R - 0.3 + in.aa, d);
    let fill = mix(in.color, frame.edge.rgb, edge * 0.85);
    return vec4<f32>(fill, 1.0) * disc * in.alpha;
}

// ---------------------------------------------------------------- marks

struct MarkOut {
    @builtin(position) position: vec4<f32>,
    // Offset from the centre in CSS px.
    @location(0) px: vec2<f32>,
    @location(1) @interpolate(flat) radius: f32,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) color: vec4<f32>,
}

// kind 0: a result (disc, rim, shadow); 1: a ring (selection, hover).
@vertex
fn mark_vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec2<f32>, @location(1) radius: f32,
           @location(2) kind: u32, @location(3) color: vec4<f32>) -> MarkOut {
    var out: MarkOut;
    var c = frame.vp * vec4<f32>(pos, 0.0, 1.0);
    if c.w < 0.5 {
        out.position = offscreen();
        return out;
    }
    let k = quad_corner(vi);
    let corner = vec2<f32>(select(1.0, -1.0, k % 2u == 0u), select(1.0, -1.0, k < 2u));
    let span = radius + 6.0;
    c = vec4<f32>(c.xy + corner * span * frame.dpr / frame.viewport * 2.0 * c.w, c.zw);
    out.position = c;
    out.px = vec2<f32>(corner.x, -corner.y) * span;
    out.radius = radius;
    out.kind = kind;
    out.color = color;
    return out;
}

fn cover(edge: f32, aa: f32) -> f32 {
    return clamp(edge / aa + 0.5, 0.0, 1.0);
}

fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    return top + under * (1.0 - top.a);
}

@fragment
fn mark_fs(in: MarkOut) -> @location(0) vec4<f32> {
    let aa = 1.0 / frame.dpr;
    let d = length(in.px);
    if in.kind == 1u {
        let ring = cover(1.0 - abs(d - in.radius), aa);
        return in.color * ring;
    }
    let shadow = frame.shadow * 0.45 * cover(in.radius + 1.5 - length(in.px - vec2<f32>(0.0, 1.5)), aa);
    let rim = frame.rim * cover(in.radius + 1.0 - d, aa);
    let fill = in.color * cover(in.radius - 1.0 - d, aa);
    return over(fill, over(rim, shadow));
}
