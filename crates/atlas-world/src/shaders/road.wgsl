// Roads (port of roadMaterial). `road` is (along metres, across -1 … 1, kind, half width):
// kind 0 highway, 1 street, 2 track, 3 deck side, 4 pillar.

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

@fragment
fn fs_road(in: RoadOut) -> @location(0) vec4<f32> {
    let p = in.world;
    let n = normalize(in.normal);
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
    let grit = noise(p.xz * 0.5) * 0.012;
    let asphalt = mix(pal(23), pal(24), is_highway) + grit;
    var albedo = mix(asphalt, pal(25), is_track);
    let px = fwidth(metres) + 0.001;
    let dash = step(fract(along / 9.0), 0.4);
    let edge = half - 0.6;
    let highway_lines = line(metres, px, edge, 0.1) + line(metres, px, -edge, 0.1)
        + line(metres, px, half * 0.5, 0.07) * dash + line(metres, px, -half * 0.5, 0.07) * dash;
    let centre = line(metres, px, 0.18, 0.06) + line(metres, px, -0.18, 0.06);
    albedo = mix(albedo, pal(27), min(highway_lines * is_highway, 1.0));
    albedo = mix(albedo, pal(28), min(centre * (is_highway + is_street), 1.0));
    albedo = mix(albedo, pal(27), min((line(metres, px, edge, 0.06) + line(metres, px, -edge, 0.06)) * is_street * 0.6, 1.0));
    albedo = mix(albedo, pal(26), is_structure);
    let surface = lit(albedo, n, 1.0);
    // Traffic: cars as small moving blocks of paint by day, head and tail lights by night.
    let night = g.light_dir.w;
    let lane = select(-1.0, 1.0, metres > 0.0);
    let lane_centre = abs(abs(metres) - half * 0.5);
    let speed = mix(12.0, 26.0, is_highway);
    let flow = along * lane - seconds() * speed;
    let slot = floor(flow / 23.0);
    let car = step(fract(flow / 23.0), 0.2) * step(0.45, hash2(vec2<f32>(slot, lane + kind * 3.0))) * ss(1.4, 0.9, lane_centre);
    let road_only = (1.0 - is_structure) * (1.0 - is_track);
    let paint = mix(vec3<f32>(0.5, 0.05, 0.05), vec3<f32>(0.7, 0.7, 0.72), hash2(vec2<f32>(slot, 7.0)));
    let day_cars = mix(surface, lit(paint, n, 1.0), car * road_only * (1.0 - night) * ss(900.0, 300.0, dist));
    let beams = mix(vec3<f32>(4.0, 0.25, 0.12), vec3<f32>(3.5, 3.2, 2.6), step(0.0, lane)) * car * road_only * night;
    // Sodium street lights: pools every 32 m, a warm line from afar.
    let o = (fract(along / 32.0) - 0.5) * 32.0;
    let pool = exp(o * o / -60.0) * (1.0 - abs(across) * 0.3);
    let far = ss(300.0, 2500.0, dist);
    let sodium = pal(29) * mix(pool * 0.35, 0.05, far) * night * road_only * mix(0.6, 1.1, is_highway);
    return vec4<f32>(haze(day_cars + beams + sodium, p), 1.0);
}
