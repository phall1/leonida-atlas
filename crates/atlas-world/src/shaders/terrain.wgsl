// Terrain land: sand, scrub, forest, wetland, city ground and rock, lit by the sun, with the
// city's lights at night; and the water over it (port of terrainMaterial).

struct TerrainIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) field: vec4<f32>,
    @location(3) extra: vec2<f32>,
}

struct TerrainOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) field: vec4<f32>,
    @location(3) extra: vec2<f32>,
}

@vertex
fn vs_terrain(v: TerrainIn) -> TerrainOut {
    var out: TerrainOut;
    out.position = g.view_proj * vec4<f32>(v.position, 1.0);
    out.world = v.position;
    out.normal = v.normal;
    out.field = v.field;
    out.extra = v.extra;
    return out;
}

// The city's lights at night: a light every ~14 m. A light is never drawn smaller than a pixel;
// as it grows it dims by the same area, so the city's glow is as bright from afar as close up,
// where the lights blend into their average.
fn city_lights(p: vec3<f32>, urban: f32) -> vec3<f32> {
    let cell = p.xz / 14.0;
    let id = floor(cell);
    let h = hash2(id);
    let spot = vec2<f32>(hash2(id + 17.3), hash2(id + 41.9)) * 0.6 + 0.2;
    let d = length(fract(cell) - spot) * 14.0;
    let pixel = length(fwidth(p.xz));
    let radius = max(1.2, pixel * 0.8);
    let dim = (1.2 / radius) * (1.2 / radius);
    let point = ss(radius, 0.0, d) * step(0.45, h) * dim;
    // 55% of cells lit, each a smoothstep disc of radius 1.2 m (about 0.3 of its area lit).
    let average = 0.55 * 0.3 * 3.14159 * 1.44 / 196.0;
    let sparkle = mix(average, point, 1.0 - ss(4.0, 10.0, radius));
    let warm = mix(pal(29), pal(30), step(0.85, h));
    return warm * sparkle * 6.0 * urban * g.light_dir.w;
}

@fragment
fn fs_terrain(in: TerrainOut) -> @location(0) vec4<f32> {
    let p = in.world;
    let n = normalize(in.normal);
    let dist = length(g.eye.xyz - p);
    let detail = 1.0 - ss(3000.0, 12000.0, dist);
    let n1 = noise(p.xz * 0.004);
    let n2 = noise(p.xz * 0.03 + 1.7);
    let n3 = noise(p.xz * 0.21 + 3.1) * detail;
    let grain = n1 * 0.5 + n2 * 0.35 + n3 * 0.15;
    // Coast with a little irregularity so the tile grid never shows.
    let land = in.field.x + n2 * 3.5 + n3 * 1.5;
    let sand = ss(-3.0, 3.0, in.field.y + n2 * 6.0);
    let forest = ss(-6.0, 6.0, in.field.z + n1 * 14.0);
    let urban = ss(-8.0, 8.0, in.field.w);
    let wet = ss(-10.0, 10.0, in.extra.x + n1 * 12.0);
    let shore_sand = ss(16.0, 3.0, land) * (1.0 - urban * 0.8);
    let scrub = mix(pal(0), pal(1), grain * 0.5 + 0.5);
    let canopy = mix(pal(2), pal(3), ss(-0.4, 0.6, n3 + n2 * 0.6));
    let marsh = mix(pal(4), pal(5), ss(0.1, 0.5, n2 + n1 * 0.5));
    let paving = mix(pal(7), pal(8), ss(-0.5, 0.6, n3));
    let city = mix(paving, pal(6), ss(0.35, 0.6, n2) * 0.6);
    let beach = mix(pal(9), pal(10), ss(5.0, 0.0, land));
    let rock = mix(pal(11), pal(12), grain * 0.5 + 0.5);
    var albedo = scrub;
    albedo = mix(albedo, marsh, wet);
    albedo = mix(albedo, canopy, forest);
    albedo = mix(albedo, city, urban);
    albedo = mix(albedo, beach, max(sand, shore_sand));
    let steep = ss(0.86, 0.7, n.y) * (1.0 - urban);
    albedo = mix(albedo, rock, steep);
    // Forest canopies are lumpy: shade the crowns.
    let crowns = mix(1.0, ss(-0.6, 0.5, n3) * 0.5 + 0.6, forest * detail);
    let ground = lit(albedo, n, crowns);
    let land_color = ground + city_lights(p, urban);
    // Water: the sea (heights below 0 give its depth) and lakes (depth from the shore).
    let depth = max(in.extra.y, -land * 0.08);
    let sea = water(p, depth, land);
    let is_water = ss(0.6, -0.6, land);
    return vec4<f32>(haze(mix(land_color, sea, is_water), p), 1.0);
}
