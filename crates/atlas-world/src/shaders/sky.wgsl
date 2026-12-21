// The sky behind everything (the atmosphere's sky-view table, the sun's disc, the moon's glow
// and the stars at night), and the open ocean beyond the tiles, to the horizon.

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
fn fs_sky(in: SkyOut) -> Frag {
    // `inv_view_proj` is the eye-relative inverse: clip space to a direction from the eye.
    let far = g.inv_view_proj * vec4<f32>(in.ndc, 0.5, 1.0);
    let dir = normalize(far.xyz / far.w);
    let above = vec3<f32>(dir.x, max(dir.y, 0.0), dir.z);
    var sky = sky_radiance(dir);
    // The sun's disc (a little larger than life, limb-darkened) through the air before it.
    let c = dot(dir, normalize(g.sun_dir.xyz));
    let radius = 0.0075;
    let x = clamp((1.0 - c) / (radius * radius * 0.5), 0.0, 1.0);
    let limb = sqrt(max(1.0 - x, 0.0));
    let disc = ss(1.0, 0.85, x) * (0.4 + 0.6 * limb);
    let pos = eye_position();
    let r = length(pos);
    let sun_t = textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, dir.y), 0.0).rgb;
    sky += sun_t * disc * 900.0 * ss(-0.01, 0.0, dir.y);
    // The moon: a soft cool glow round it at night.
    let moon = normalize(g.light_dir.xyz);
    let mc = dot(dir, moon);
    let moon_on = g.light_dir.w * step(g.sun_dir.y, -0.05);
    sky += g.light.rgb * (ss(0.99985, 0.99992, mc) * 18.0 + pow(max(mc, 0.0), 300.0) * 0.08) * moon_on;
    // Stars: hashed cells on the sphere, fading in at night and toward the zenith.
    let cell = vec2<f32>(above.x / (above.y + 1.2), above.z / (above.y + 1.2)) * 380.0;
    let id = floor(cell);
    let h = hash2(id);
    let star = ss(0.18, 0.0, length(fract(cell) - 0.5)) * step(0.985, h) * (hash2(id + 3.3) * 1.6 + 0.3);
    sky += vec3<f32>(star) * 0.25 * g.light_dir.w * ss(0.05, 0.4, dir.y);
    // Nothing there: no view depth.
    var out: Frag;
    out.color = vec4<f32>(balance(sky), 0.0);
    out.depth = vec4<f32>(0.0);
    return out;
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
fn fs_ocean(in: OceanOut) -> Frag {
    let p = in.world;
    let lit = water(p, 60.0, -1000.0, shadow(p, vec3<f32>(0.0, 1.0, 0.0)), 0.0);
    return frag(finish(lit, vec3<f32>(0.0), p), in.position);
}
