// Roads (port of roadMaterial, physically lit). `road` is (along metres, across -1 … 1, kind,
// half width): kind 0 highway, 1 street, 2 track, 3 deck side, 4 pillar. Asphalt with the
// markings its class carries, concrete decks and pillars, in the sun's shadows. At night the
// recorded roads carry street lights: a lamp every 40 m along highways (both sides, staggered)
// and every 32 m along streets, each a bright head over the kerb and a pool of sodium light.

struct RoadIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) road: vec4<f32>,
}

struct RoadOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) road: vec4<f32>,
}

@vertex
fn vs_road(v: RoadIn) -> RoadOut {
    var out: RoadOut;
    out.position = nudge(g.view_proj * vec4<f32>(v.position, 1.0), 0.00002);
    out.world = v.position;
    out.normal = v.normal;
    out.road = v.road;
    return out;
}

// A painted line `width` metres wide at `offset` across, faded where a pixel spans more.
fn line(metres: f32, px: f32, offset: f32, width: f32) -> f32 {
    return ss(width + px, width, abs(metres - offset)) * ss(0.6, 0.12, px);
}

// Street lights along one side of a road (`side` ±1): the lamp head as seen from above and the
// pool of light it casts on the asphalt. `spacing` metres apart, offset by `phase`.
fn lamps(along: f32, metres: f32, half: f32, side: f32, spacing: f32, phase: f32, px: f32) -> vec2<f32> {
    let o = (fract((along + phase) / spacing) - 0.5) * spacing;
    let kerb = metres - side * (half - 0.4);
    // The head: about 0.6 m, never smaller than a pixel (dimmed by area so the far line glows the
    // same as the near lamps).
    let r = max(0.6, px * 0.7);
    let head = ss(r, r * 0.3, length(vec2<f32>(o, kerb))) * (0.6 / r) * (0.6 / r);
    // The pool: the light on the asphalt from this lamp and its two neighbours, each a point
    // source about 9 m up (illuminance falls as h / (h² + d²)^1.5, 1 straight under a lamp), so
    // pools run into one another along the road instead of standing apart as blobs.
    let h2 = 81.0;
    let across = kerb * kerb + h2;
    let near = h2 * 9.0 / pow(across + o * o, 1.5);
    let before = h2 * 9.0 / pow(across + (o - spacing) * (o - spacing), 1.5);
    let after = h2 * 9.0 / pow(across + (o + spacing) * (o + spacing), 1.5);
    let pool = near + before + after;
    return vec2<f32>(head, pool);
}

@fragment
fn fs_road(in: RoadOut, @builtin(front_facing) front: bool) -> Frag {
    let p = in.world;
    var n = normalize(in.normal);
    let v = view_dir(p);
    if (dot(n, v) < 0.0 && n.y < 0.5) {
        n = -n;
    }
    let along = in.road.x;
    let across = in.road.y;
    let kind = in.road.z;
    let half = in.road.w;
    let is_highway = step(kind, 0.5);
    let is_street = step(0.5, kind) * step(kind, 1.5);
    let is_track = step(1.5, kind) * step(kind, 2.5);
    let is_structure = step(2.5, kind);
    let metres = across * half;
    let dist = length(g.eye.xyz - p);
    let px = fwidth(metres) + 0.001;
    // Asphalt: worn darker in the wheel tracks, with fine aggregate.
    let grit = noise(p.xz * 0.5) * 0.010 + noise(p.xz * 3.1) * 0.006 * ss(1.0, 0.2, px);
    let lane = abs(abs(metres) - half * 0.5);
    let worn = ss(1.4, 0.4, abs(lane - 0.9)) * 0.012 * (1.0 - is_track);
    let asphalt = mix(pal(23), pal(24), is_highway) + grit - worn;
    var albedo = mix(asphalt, pal(25), is_track);
    let dash = step(fract(along / 9.0), 0.4);
    let edge = half - 0.6;
    let highway_lines = line(metres, px, edge, 0.1) + line(metres, px, -edge, 0.1)
        + line(metres, px, half * 0.5, 0.07) * dash + line(metres, px, -half * 0.5, 0.07) * dash;
    let centre = line(metres, px, 0.18, 0.06) + line(metres, px, -0.18, 0.06);
    let paint_share = min(highway_lines * is_highway, 1.0) + min(centre * (is_highway + is_street), 1.0);
    albedo = mix(albedo, pal(27), min(highway_lines * is_highway, 1.0));
    albedo = mix(albedo, pal(28), min(centre * (is_highway + is_street), 1.0));
    albedo = mix(albedo, pal(27), min((line(metres, px, edge, 0.06) + line(metres, px, -edge, 0.06)) * is_street * 0.6, 1.0));
    // Decks and pillars: cast concrete, darker where water and grime run down.
    let streak = noise(vec2<f32>(along * 0.4, p.y * 0.05)) * 0.04;
    albedo = mix(albedo, pal(26) + streak, is_structure);
    var s = surface(albedo, mix(mix(0.88, 0.6, clamp(paint_share, 0.0, 1.0)), 0.9, is_structure));
    // The underside of a deck and the foot of a pillar see little sky.
    s.ao = mix(1.0, 0.55, is_structure * ss(0.3, -0.5, n.y));
    let sh = shadow(p, n);
    let lit = light(s, p, n, v, sh);
    // Street lights at night.
    let night = g.light_dir.w;
    let road_only = (1.0 - is_structure) * (1.0 - is_track);
    let a = lamps(along, metres, half, 1.0, mix(32.0, 40.0, is_highway), 0.0, px);
    let b = lamps(along, metres, half, -1.0, 40.0, 20.0, px) * is_highway;
    let far = ss(250.0, 2500.0, dist);
    let pools = mix((a.y + b.y) * 0.022, 0.0025, far);
    let heads = (a.x + b.x) * 10.0;
    let sodium = pal(29) * (pools * albedo * 25.0 + heads) * night * road_only;
    return frag(finish(lit, sodium, p), in.position);
}
