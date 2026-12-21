// Terrain land and the water over it (port of terrainMaterial, physically lit): sand, scrub,
// forest, wetland, city ground and rock from the tile's distance fields, each with its own
// roughness and fine relief, in the sun's cascaded shadows. Water is the sea (heights below 0
// give its depth) and lakes. At night the city's ground takes a faint glow from its street lights.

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

// Tilts normal `n` by a height gradient `d` (metres per metre along world x and z).
fn bump(n: vec3<f32>, d: vec2<f32>) -> vec3<f32> {
    return normalize(n - vec3<f32>(d.x, 0.0, d.y));
}

@fragment
fn fs_terrain(in: TerrainOut) -> @location(0) vec4<f32> {
    let p = in.world;
    var n = normalize(in.normal);
    let v = view_dir(p);
    let dist = length(g.eye.xyz - p);
    let px = length(fwidth(p.xz));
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
    let beachy = max(sand, shore_sand);
    let scrub = mix(pal(0), pal(1), grain * 0.5 + 0.5);
    let canopy = mix(pal(2), pal(3), ss(-0.4, 0.6, n3 + n2 * 0.6));
    let marsh = mix(pal(4), pal(5), ss(0.1, 0.5, n2 + n1 * 0.5));
    let paving = mix(pal(7), pal(8), ss(-0.5, 0.6, n3));
    let city = mix(paving, pal(6), ss(0.35, 0.6, n2) * 0.6);
    // Sand darkens and glosses where the swash wets it.
    let swash = ss(6.0, 1.0, land) * (1.0 - urban);
    let beach = mix(pal(9), pal(10), swash);
    let rock = mix(pal(11), pal(12), grain * 0.5 + 0.5);
    var albedo = scrub;
    var rough = 0.92;
    albedo = mix(albedo, marsh, wet);
    albedo = mix(albedo, canopy, forest);
    rough = mix(rough, 0.85, forest);
    albedo = mix(albedo, city, urban);
    rough = mix(rough, 0.78, urban);
    albedo = mix(albedo, beach, beachy);
    rough = mix(rough, mix(0.95, 0.35, swash), beachy);
    let steep = ss(0.86, 0.7, n.y) * (1.0 - urban);
    albedo = mix(albedo, rock, steep);
    // Fine relief: crowns in the forest, tussocks in the marsh, ripples in the sand.
    let fine = ss(2.5, 0.4, px);
    let crowns = noise_d(p.xz * 0.16 + 5.3);
    let tussock = noise_d(p.xz * 0.45 + 1.1);
    let ripple = noise_d(vec2<f32>(p.x * 0.9 + p.z * 0.3, p.z * 0.25) + 2.7);
    var d = crowns.yz * 0.16 * 0.9 * forest + tussock.yz * 0.45 * 0.12 * wet * (1.0 - forest) + ripple.yz * 0.9 * 0.03 * beachy * (1.0 - swash);
    n = bump(n, d * fine);
    // Crowns shade one another: the hollows between them are darker.
    let crown_ao = mix(1.0, ss(-0.7, 0.5, crowns.x) * 0.55 + 0.45, forest * fine)
        * mix(1.0, ss(-0.6, 0.4, n3) * 0.3 + 0.7, forest * detail * (1.0 - fine));
    // The Everglades: standing water among the sawgrass, a mirror of the sky.
    let pools = ss(0.05, 0.25, noise(p.xz * 0.035 + 7.7) + noise(p.xz * 0.11) * 0.4) * wet * (1.0 - forest) * (1.0 - urban);
    albedo = mix(albedo, albedo * 0.35, pools);
    rough = mix(rough, 0.08, pools);
    var s = surface(albedo, rough);
    s.ao = crown_ao;
    let sh = shadow(p, n);
    let lit_land = light(s, p, n, v, sh);
    // The city's ground glows faintly at night from its street lights (bounce light, no points).
    let glow = pal(29) * urban * g.light_dir.w * 0.004 * (0.7 + 0.3 * n2);
    // Water: the sea (heights below 0 give its depth) and lakes (depth from the shore).
    let depth = max(in.extra.y, -land * 0.08);
    let sea = water(p, depth, land, sh);
    let is_water = ss(0.6, -0.6, land);
    var out: Lit;
    out.direct = mix(lit_land.direct, sea.direct, is_water);
    out.ambient = mix(lit_land.ambient, sea.ambient, is_water);
    return finish(out, glow * (1.0 - is_water), p);
}
