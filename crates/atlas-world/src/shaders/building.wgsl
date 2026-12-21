// Recorded buildings (port of buildingMaterial). Footprints and heights are data; the facade is
// only a rendering of what any building has: floors of windows (about 3.6 m a floor), walls in a
// few neutral tones, glass that reflects the sky on towers, and windows lit at night. Nothing
// here says what a particular building looks like. A footprint of unknown height stands one
// storey, its lower bound, and is drawn a little flatter.

struct BuildingIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) building: vec4<f32>,
    @location(3) tint: f32,
}

struct BuildingOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) building: vec4<f32>,
    @location(3) tint: f32,
}

@vertex
fn vs_building(v: BuildingIn) -> BuildingOut {
    var out: BuildingOut;
    out.position = g.view_proj * vec4<f32>(v.position, 1.0);
    out.world = v.position;
    out.normal = v.normal;
    out.building = v.building;
    out.tint = v.tint;
    return out;
}

@fragment
fn fs_building(in: BuildingOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let along = in.building.x;
    let up = in.building.y;
    let height = in.building.z;
    let known = in.building.w;
    let seed = in.tint;
    let p = in.world;
    var n = normalize(in.normal);
    let v = view_dir(p);
    // Walls draw from both sides: light the side that faces the camera.
    if (dot(n, v) < 0.0 && n.y < 0.5) {
        n = -n;
    }
    let roof = step(0.5, n.y);
    // Neutral stucco and concrete tones.
    let wall_tone = mix(mix(pal(15), pal(16), step(0.38, seed)), mix(pal(17), pal(18), step(0.82, seed)), step(0.66, seed));
    let wall = mix(wall_tone * 0.86, wall_tone, known);
    // Floors and window bays; towers are mostly glass.
    let tall = ss(30.0, 90.0, height) * known;
    let bay = mix(3.2, 2.2, tall);
    let fy = up / 3.6;
    let fx = along / bay;
    let in_floor = fract(fy);
    let in_bay = fract(fx);
    let sill = mix(0.3, 0.12, tall);
    let jamb = mix(0.2, 0.06, tall);
    let pane = step(sill, in_floor) * step(in_floor, 0.88) * step(jamb, in_bay) * step(in_bay, 1.0 - jamb);
    // No windows below the first floor's sill or in the parapet.
    let facade = step(1.2, up) * step(up, height - 0.9) * (1.0 - roof);
    // Far away a pixel spans several floors: blend to the facade's average.
    let px = fwidth(fy) + fwidth(fx);
    let detail = ss(0.9, 0.3, px);
    let coverage = mix(0.45, 0.75, tall);
    let glass_share = mix(coverage, pane, detail) * facade;
    let reflection = sky_color(reflect(-v, n));
    let f = fresnel(n, v, 0.05);
    let interior = pal(21) * (g.ambient.rgb + g.light.rgb * 0.25);
    let glass = mix(interior, reflection * vec3<f32>(0.78, 0.84, 0.9), clamp(f + mix(0.1, 0.26, tall), 0.0, 1.0));
    // Contact shadow at the foot of the walls.
    let ao = mix(0.62, 1.0, max(ss(0.0, 6.0, up), roof));
    let roof_tone = mix(pal(19), pal(20), seed);
    let opaque = lit(mix(wall, roof_tone, roof), n, 1.0) * ao;
    let surface = mix(opaque, glass, glass_share);
    // Night: about a third of the windows lit, warm, steady per window.
    let window = floor(fx) + seed * 131.0 + floor(fy) * 17.13;
    let on = step(0.64, hash2(vec2<f32>(window, seed * 53.0)));
    let lit3 = mix(0.07 * coverage, on * pane, detail) * facade;
    let lights = pal(22) * lit3 * g.horizon.w;
    return vec4<f32>(haze(surface + lights, p), 1.0);
}
