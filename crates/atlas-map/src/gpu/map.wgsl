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
}

struct Draw {
    color: vec4<f32>,
    extra: vec4<f32>,
    // Line width and dash period in device pixels.
    width: f32,
    dash: f32,
    pad0: f32,
    pad1: f32,
    more: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
// The land mask blurred twice: red narrow (the shoreline), green wide (the shallows).
@group(0) @binding(1) var shore_field: texture_2d<f32>;
@group(0) @binding(2) var shore_sampler: sampler;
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
    let near = select(vec2<f32>(0.0), textureSampleLevel(shore_field, shore_sampler, st, 0.0).rg, inside);
    let q = in.position.xy / frame.viewport - vec2<f32>(0.5, 0.45);
    let vignette = 1.0 - dot(q, q) * 0.9;
    let deep = draw.extra.rgb * (0.78 + 0.3 * vignette);
    let shallow = mix(draw.extra.rgb, draw.color.rgb, 0.6);
    var c = mix(deep, shallow, smoothstep(0.0, 0.55, near.g) * 0.75);
    c += draw.more.rgb * smoothstep(0.04, 0.5, near.r) * draw.width;
    return vec4<f32>(srgb_to_linear(c), 1.0);
}

// ---------------------------------------------------------------- fills

@vertex
fn fill_vs(@location(0) pos: vec2<f32>) -> @builtin(position) vec4<f32> {
    return frame.vp * vec4<f32>(pos, 0.0, 1.0);
}

@fragment
fn fill_fs() -> @location(0) vec4<f32> {
    return draw.color;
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
    let r = draw.width * 0.5 + 1.0;
    let corner = quad_corner(vi);
    let along = select(0.0, 1.0, corner >= 2u);
    let side = select(1.0, -1.0, corner == 0u || corner == 2u);
    let p = mix(sa, sb, along) + dir * (along * 2.0 - 1.0) * r + nrm * side * r;
    out.position = vec4<f32>(p / frame.viewport * 2.0 - 1.0, 0.0, 1.0);
    out.p = p;
    out.a = sa;
    out.b = sb;
    return out;
}

@fragment
fn line_fs(in: LineOut) -> @location(0) vec4<f32> {
    let ab = in.b - in.a;
    let l2 = dot(ab, ab);
    let t = select(0.0, clamp(dot(in.p - in.a, ab) / l2, 0.0, 1.0), l2 > 0.0);
    let dist = length(in.p - (in.a + ab * t));
    var a = clamp(draw.width * 0.5 - dist + 0.5, 0.0, 1.0);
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
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) aa: f32,
    @location(4) @interpolate(flat) icon: f32,
}

fn mix_clamped(a: f32, b: f32, t: f32) -> f32 {
    return mix(a, b, clamp(t, 0.0, 1.0));
}

// A place: a small dot of its tone, then a blip (plate, rim, centre) from its icon zoom.
// meta is layer | tier << 8; state bit 0 hides it (decluttered), bit 1 dims it.
@vertex
fn point_vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec2<f32>, @location(1) color: vec4<f32>,
            @location(2) meta: u32, @location(3) state: u32) -> PointOut {
    var out: PointOut;
    let layer = meta & 255u;
    let tier = (meta >> 8u) & 255u;
    var c = frame.vp * vec4<f32>(pos, 0.0, 1.0);
    if c.w < 0.5 || ((frame.layers >> layer) & 1u) == 0u || (state & 1u) == 1u {
        out.position = offscreen();
        return out;
    }
    // Tilted, the far side of the map is further away: detail follows each place's own zoom.
    let zoom = frame.zoom - log2(max(c.w / frame.dist, 0.05));
    let early = tier <= 1u && ((frame.early >> layer) & 1u) == 1u;
    let minz = select(TIER_ZOOM[min(tier, 3u)], 0.0, early);
    let fade = clamp((zoom - minz) / 0.7, 0.0, 1.0);
    if fade <= 0.0 {
        out.position = offscreen();
        return out;
    }
    let icon = (tier == 0u && zoom > ICON_ZOOM) || zoom > 15.6;
    var r: f32;
    if tier == 0u {
        r = select(mix_clamped(2.6, 4.4, (zoom - 9.5) / 2.5), mix_clamped(7.5, 12.5, (zoom - ICON_ZOOM) / 3.5), icon);
    } else {
        r = select(mix_clamped(2.2, 5.0, (zoom - 12.6) / 3.0), mix_clamped(8.0, 11.0, (zoom - 15.6) / 2.5), icon);
    }
    let k = quad_corner(vi);
    let corner = vec2<f32>(select(1.0, -1.0, k % 2u == 0u), select(1.0, -1.0, k < 2u));
    let span = (r + 4.0) * frame.dpr;
    c = vec4<f32>(c.xy + corner * span / frame.viewport * 2.0 * c.w, c.zw);
    out.position = c;
    out.uv = corner * (r + 4.0) / r;
    out.aa = 1.4 / (r * frame.dpr);
    out.color = srgb_to_linear(color.rgb);
    // Detail dots stay low-contrast: a density, not a field of marks.
    let quiet = select(1.0, 0.7, !icon && tier > 0u);
    out.alpha = fade * quiet * select(1.0, 0.28, (state & 2u) == 2u) * frame.dim;
    out.icon = select(0.0, 1.0, icon);
    return out;
}

@fragment
fn point_fs(in: PointOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    let R = 0.92;
    let disc = 1.0 - smoothstep(R - in.aa, R + in.aa, d);
    var fill: vec3<f32>;
    if in.icon > 0.5 {
        // A dark plate with a rim and a centre in the layer's tone.
        let rim = smoothstep(R - 0.16 - in.aa, R - 0.16 + in.aa, d);
        fill = mix(frame.plate.rgb, in.color, rim * 0.75);
        let centre = 1.0 - smoothstep(0.34 - in.aa, 0.34 + in.aa, d);
        fill = mix(fill, in.color, centre);
    } else {
        // A small dot with an edge, so it reads on roads.
        let edge = smoothstep(R - 0.3 - in.aa, R - 0.3 + in.aa, d);
        fill = mix(in.color, frame.edge.rgb, edge * 0.85);
    }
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
