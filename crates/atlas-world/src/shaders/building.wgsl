// Recorded buildings (port of buildingMaterial, physically lit). Footprints and heights are
// data; the facade is a rendering of what any building of that kind has, chosen from the
// building's own recorded attributes and nothing else, the same every frame:
//
// - towers of 60 m and more, most of them curtain walls of coated glass on aluminium mullions,
//   with a slight warp from pane to pane;
// - other buildings of 22 m and more, Miami's white residential towers: slab edges, glass
//   balustrades and deep shadowed balconies;
// - big low footprints (over 3,500 m²): precast concrete panels, few windows;
// - the rest: stucco walls with punched windows (pastel on small mid-rises), shopfronts on the
//   ground floor of taller ones;
// - a footprint of unknown height stands one storey, its lower bound, plain and a little flatter.
//
// Roofs are flat behind a parapet (the recorded height is the parapet's top). At night windows
// light up building by building and floor by floor, warm in homes and cooler in offices, fewer as
// the night goes on (sky.holo's occupancy).

struct BuildingIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) building: vec4<f32>,
    @location(3) style: vec4<f32>,
}

struct BuildingOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) building: vec4<f32>,
    @location(3) style: vec4<f32>,
}

@vertex
fn vs_building(v: BuildingIn) -> BuildingOut {
    var out: BuildingOut;
    out.position = g.view_proj * vec4<f32>(v.position, 1.0);
    out.world = v.position;
    out.normal = v.normal;
    out.building = v.building;
    out.style = v.style;
    return out;
}

// How much of a pixel `w` wide (in periods) round `x` a pulse train covers: 1 on [a, b] of
// every unit period. The exact box filter, so window grids neither shimmer nor moiré.
fn pulse_integral(x: f32, a: f32, b: f32) -> f32 {
    return floor(x) * (b - a) + clamp(fract(x), a, b) - a;
}

fn pulse(x: f32, a: f32, b: f32, w: f32) -> f32 {
    let h = max(w, 1e-4) * 0.5;
    return (pulse_integral(x + h, a, b) - pulse_integral(x - h, a, b)) / (2.0 * h);
}

// A window's light at night: `cell` names the window, `local` is where in it (0 … 1 across, up).
// Homes light room by room; offices light whole floors (`floor_on`), with a few rooms dark.
fn window_light(cell: vec2<f32>, seed: f32, busy: f32, office: f32, local: vec2<f32>) -> vec3<f32> {
    let h = hash2(cell + vec2<f32>(seed * 517.0, seed * 91.0));
    let on = select(step(h, busy), step(h, 0.85), office > 0.5);
    let k = hash2(cell.yx * 1.7 + seed * 29.0);
    let warm = pal(22);
    let neutral = mix(pal(22), vec3<f32>(1.0, 0.92, 0.8), 0.6);
    let cool = vec3<f32>(0.8, 0.9, 1.0);
    var color = mix(warm, neutral, step(0.55, k));
    color = mix(color, cool, step(0.88 - office * 0.6, k));
    // Brighter toward the ceiling, and a few blinds half drawn.
    let ceiling = mix(0.55, 1.25, local.y);
    let blind = mix(1.0, 0.35, step(0.8, hash1(h * 91.0)) * step(0.55, local.y));
    let level = mix(0.55, 1.2, hash1(h * 13.0));
    return color * on * ceiling * blind * level;
}

// Whether an office floor is lit (whole floors at once), with `busy` the share lit.
fn floor_on(floor: f32, seed: f32, busy: f32) -> f32 {
    return step(hash2(vec2<f32>(floor + seed * 313.0, seed * 7.0)), busy);
}

@fragment
fn fs_building(in: BuildingOut, @builtin(front_facing) front: bool) -> Frag {
    let along = in.building.x;
    let up = in.building.y;
    let height = in.building.z;
    let known = in.building.w;
    let seed = in.style.x;
    let area = in.style.y;
    let part = in.style.z;
    let p = in.world;
    var n = normalize(in.normal);
    let v = view_dir(p);
    // Walls draw from both sides: light the side that faces the camera.
    if (dot(n, v) < 0.0 && abs(n.y) < 0.5) {
        n = -n;
    }
    let is_roof = step(0.5, part) * step(part, 1.5);
    let is_parapet = step(1.5, part) * step(part, 2.5);
    let is_cap = step(2.5, part);
    let is_wall = 1.0 - is_roof - is_parapet - is_cap;
    let night = g.horizon.w;
    let occupancy = g.ambient.w;
    let dist = length(g.eye.xyz - p);
    // The building's kind, from its recorded height and footprint.
    let tower = known * step(60.0, height) * step(seed, 0.68);
    let residential = known * step(22.0, height) * (1.0 - tower);
    let big = (1.0 - tower) * (1.0 - residential) * step(3500.0, area);
    let small = (1.0 - tower) * (1.0 - residential) * (1.0 - big);
    // Neutral stucco and concrete tones from the palette, and Miami's pastels on small mid-rises.
    let wall_tone = mix(mix(pal(15), pal(16), step(0.38, seed)), mix(pal(17), pal(18), step(0.82, seed)), step(0.66, seed));
    let hue = fract(seed * 7.31);
    let pastel = mix(mix(vec3<f32>(0.93, 0.72, 0.72), vec3<f32>(0.66, 0.86, 0.78), step(0.3, hue)),
        mix(vec3<f32>(0.95, 0.88, 0.62), vec3<f32>(0.62, 0.8, 0.9), step(0.8, hue)), step(0.55, hue));
    let is_pastel = small * known * step(6.0, height) * step(height, 24.0) * step(area, 1800.0) * step(0.35, fract(seed * 3.7));
    var wall = mix(wall_tone, wall_tone * pastel * 1.15, is_pastel * 0.7);
    wall = mix(wall, mix(pal(15), vec3<f32>(0.86, 0.86, 0.84), 0.6), residential);
    wall = mix(wall * 0.88, wall, known);

    // Floors and bays, per kind.
    let floor_h = mix(mix(3.4, 3.1, residential), 3.9, tower);
    let bay = mix(mix(mix(4.2, 3.0, step(0.5, fract(seed * 5.3))), 3.6, residential), 1.5, tower);
    let fy = up / floor_h;
    let fx = along / bay;
    let cell = vec2<f32>(floor(fx), floor(fy));
    let local = vec2<f32>(fract(fx), fract(fy));
    // A pixel's footprint in bays and floors: patterns are box-filtered over it (no shimmer), and
    // what is per window (lit or not, blinds, tilt) fades to its average before it would alias.
    // (Derivatives are taken here, in uniform control flow, as WGSL requires.)
    let wx = fwidth(fx);
    let wy = fwidth(fy);
    let panels = along / 6.0;
    let pw = fwidth(panels);
    let w_up = fwidth(up) + 1e-4;
    let shops = along / 5.0;
    let w_shops = fwidth(shops);
    let detail = ss(0.45, 0.18, max(wx, wy));
    let facade_zone = step(0.6, up) * step(up, height - 0.9) * is_wall;
    let tangent = normalize(vec3<f32>(n.z, 0.0, -n.x) + vec3<f32>(1e-5, 0.0, 0.0));
    // Per window: some with blinds or curtains drawn, some rooms brighter than others.
    let wh = hash2(cell + vec2<f32>(seed * 157.0, seed * 59.0));
    let blinds = step(0.78, wh) * detail;

    var glass_share = 0.0;
    var frame_n = n;
    var ao = 1.0;
    var emit_share = 0.0;
    var office = 0.0;
    // Rooms behind the glass, lit by daylight through it.
    var glass_tint = mix(vec3<f32>(0.07, 0.07, 0.068), vec3<f32>(0.11, 0.105, 0.1), wh * detail);
    var glass_f0 = 0.05;
    if (tower > 0.5) {
        // Curtain wall: spandrels at each slab, mullions between panes, a coated tint per tower.
        let spandrel = 1.0 - pulse(fy, 0.2, 1.0, wy);
        let mullion = 1.0 - pulse(fx, 0.035, 0.965, wx);
        let t = fract(seed * 11.7);
        glass_tint = mix(mix(vec3<f32>(0.03, 0.06, 0.06), vec3<f32>(0.025, 0.04, 0.07), step(0.35, t)),
            mix(vec3<f32>(0.05, 0.055, 0.06), vec3<f32>(0.06, 0.045, 0.03), step(0.85, t)), step(0.6, t));
        glass_f0 = 0.09;
        let pane = (1.0 - mullion) * (1.0 - spandrel * 0.6);
        glass_share = pane;
        // Panes are never quite flat: a small tilt per pane breaks up the reflections.
        let tilt = vec2<f32>(hash2(cell + seed * 41.0), hash2(cell.yx + seed * 17.0)) - 0.5;
        // and the wall as a whole is not quite flat either: a slow warp across it.
        let warp = vec2<f32>(noise(vec2<f32>(along * 0.04, up * 0.025) + seed * 17.0), noise(vec2<f32>(along * 0.03 + 5.0, up * 0.04)));
        frame_n = normalize(n + (tangent * (tilt.x * detail + warp.x * 1.2) + vec3<f32>(0.0, 1.0, 0.0) * (tilt.y * detail + warp.y * 1.2)) * 0.025);
        wall = mix(vec3<f32>(0.42, 0.44, 0.46), glass_tint * 1.5, spandrel);
        emit_share = pane * (1.0 - spandrel);
        office = 1.0;
    } else if (residential > 0.5) {
        // Slab edges (white), glass balustrades, and the deep balcony behind in shadow.
        let slab = 1.0 - pulse(fy, 0.11, 1.0, wy);
        let rail = pulse(fy, 0.11, 0.42, wy);
        let fin = 1.0 - pulse(fx, 0.06, 0.94, wx);
        let opening = (1.0 - slab) * (1.0 - fin);
        glass_share = opening * (1.0 - rail * 0.45);
        // The slab above shades the top of each opening.
        ao = mix(1.0, mix(0.55, 1.0, ss(0.98, 0.6, local.y)), opening * detail) * mix(1.0, 0.85, opening * (1.0 - detail));
        // The slab edge's upper bevel catches the sky.
        frame_n = normalize(n + vec3<f32>(0.0, 1.0, 0.0) * slab * ss(0.05, 0.11, local.y) * 0.6 * detail);
        glass_tint = mix(glass_tint * 0.8, vec3<f32>(0.32, 0.3, 0.27), blinds * 0.7);
        emit_share = opening * (1.0 - rail * 0.5);
    } else if (big > 0.5) {
        // Precast panels with seams, a band of glazing at street level.
        let seam = 1.0 - pulse(panels, 0.012, 0.988, pw);
        let street = pulse(up, 0.4, 3.6, w_up) * step(up, 3.7) * pulse(panels, 0.1, 0.9, pw);
        wall = wall * (1.0 - seam * 0.25);
        glass_share = street * known;
        emit_share = street;
        office = 0.5;
    } else {
        // Punched windows with a shadowing ledge over each; shopfronts at street level.
        let across = pulse(fx, 0.25, 0.75, wx);
        let pane = across * pulse(fy, 0.3, 0.84, wy);
        let ledge = across * pulse(fy, 0.84, 0.9, wy);
        let shop = step(8.0, height) * step(0.3, up) * step(up, 3.8) * pulse(shops, 0.08, 0.92, w_shops);
        let windows = select(pane * step(3.8, up), pane, height < 8.0) * known;
        glass_share = max(windows, shop);
        glass_tint = mix(glass_tint, vec3<f32>(0.4, 0.37, 0.33), blinds * 0.6 * (1.0 - shop));
        ao = 1.0 - ledge * 0.35;
        emit_share = max(windows, shop);
    }
    glass_share *= facade_zone;
    emit_share *= facade_zone;

    // Weathering: rain streaks below sills, and grime at street level.
    let streak = noise(vec2<f32>(along * 0.7, up * 0.03 + seed * 9.0)) * 0.06;
    let grime = mix(0.78, 1.0, ss(0.0, 2.5, up));
    var opaque = wall * (1.0 - streak) * grime;
    // Roofs: a pale membrane or gravel, seams and stains; the parapet's inside like the roof.
    // Roofs vary by building: white membrane, grey gravel, dark bitumen, tan.
    let rk = fract(seed * 13.1);
    var membrane = mix(pal(19), pal(20), step(0.25, rk));
    membrane = select(membrane, pal(19) * 0.75 * (0.9 + 0.2 * noise(p.xz * 3.0)), rk > 0.55 && rk <= 0.8);
    membrane = select(membrane, pal(19) * 0.38, rk > 0.8 && rk <= 0.9);
    membrane = select(membrane, mix(pal(19), pal(9), 0.5), rk > 0.9);
    let stains = 1.0 - (noise(p.xz * 0.12 + seed * 30.0) * 0.5 + 0.5) * 0.22;
    let roof_tone = membrane * stains;
    opaque = mix(opaque, roof_tone, is_roof);
    opaque = mix(opaque, roof_tone * 0.85, is_parapet);
    opaque = mix(opaque, wall * 1.05, is_cap);

    var s = surface(opaque, mix(0.85, 0.75, is_roof));
    // Glass: the tinted interior seen through it, a coated, near-mirror surface.
    s.albedo = mix(s.albedo, glass_tint, glass_share);
    s.rough = mix(s.rough, 0.05, glass_share);
    s.f0 = mix(0.04, glass_f0, glass_share);
    // Mullions and frames read as metal on curtain walls.
    s.metal = tower * (1.0 - glass_share) * is_wall * 0.6;
    // Contact shadow at the foot of the walls, and the parapet's shadow on the roof's edge.
    s.ao = ao * mix(0.55, 1.0, max(ss(0.0, 5.0, up), 1.0 - is_wall));
    s.ao *= mix(1.0, 0.75, is_parapet * ss(height - 0.2, height - 1.1, up));
    let normal = select(n, frame_n, is_wall > 0.5);
    let sh = shadow(p, n);
    let lit = light(s, p, normal, v, sh);

    // Night: windows lit, averaged over a pixel's worth of them when far away.
    // Homes are lit in the evening more than offices; each building a little busier or quieter.
    let busy = mix(0.38, 0.2, office) * occupancy * mix(0.6, 1.4, fract(seed * 23.7));
    let lit_window = window_light(cell, seed, busy, office, vec2<f32>(local.x, local.y));
    let tone = mix(pal(22), vec3<f32>(0.9, 0.92, 0.95), office * 0.5);
    // Office floors stay resolved after their windows blur into one another.
    let floors_seen = ss(0.45, 0.18, wy) * office;
    let floor_lit = mix(busy, floor_on(cell.y, seed, busy), floors_seen);
    let average = tone * select(busy, floor_lit * 0.85, office > 0.5) * 0.55;
    let resolved = lit_window * select(1.0, floor_on(cell.y, seed, busy), office > 0.5);
    let lights = mix(average, resolved, detail) * emit_share * night * 0.3;
    return frag(finish(lit, lights, p), in.position);
}
