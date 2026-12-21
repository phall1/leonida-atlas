// The sky (gradient, sun disc, stars at night) behind everything, and the open ocean beyond the
// tiles: deep water to the horizon.

struct SkyOut {
    @builtin(position) position: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var out: SkyOut;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    // `inv_view_proj` is the eye-relative inverse: clip space to a direction from the eye.
    let far = g.inv_view_proj * vec4<f32>(in.ndc, 0.5, 1.0);
    let dir = normalize(far.xyz / far.w);
    let base = sky_color(dir);
    let toward = max(dot(dir, g.sun_dir.xyz), 0.0);
    let disc = ss(0.99955, 0.99975, toward) * ss(-0.02, 0.01, dir.y);
    let sun = g.light.rgb * disc * 6.0;
    // Stars: hashed cells on the sphere, fading in at night and toward the zenith.
    let cell = vec2<f32>(dir.x / (dir.y + 1.2), dir.z / (dir.y + 1.2)) * 380.0;
    let id = floor(cell);
    let h = hash2(id);
    let star = ss(0.18, 0.0, length(fract(cell) - 0.5)) * step(0.985, h) * (hash2(id + 3.3) * 2.0 + 0.4);
    let stars = vec3<f32>(star) * g.light_dir.w * ss(0.02, 0.3, dir.y);
    return vec4<f32>(base + sun + stars, 1.0);
}

struct OceanOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn vs_ocean(@builtin(vertex_index) i: u32) -> OceanOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let reach = 150000.0;
    let world = vec3<f32>(g.eye.x + corner.x * reach, -0.35, g.eye.z + corner.y * reach);
    var out: OceanOut;
    out.position = g.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

@fragment
fn fs_ocean(in: OceanOut) -> @location(0) vec4<f32> {
    return vec4<f32>(haze(water(in.world, 60.0, -1000.0), in.world), 1.0);
}
