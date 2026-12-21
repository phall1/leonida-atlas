// Shared by every world shader: the frame's uniforms (camera, time of day from sky.holo, the
// palette), the sky, aerial haze and the lighting every surface uses (port of
// src/world/shading.ts). Surfaces shade themselves: each pixel's cost is known.

struct Globals {
    view_proj: mat4x4<f32>,
    // The inverse of the view-projection seen from the eye (no translation): clip → direction.
    inv_view_proj: mat4x4<f32>,
    // xyz the eye, w seconds (wrapped) for waves, traffic and wind.
    eye: vec4<f32>,
    // xyz toward the light (the moon at night), w night (0 day … 1 night).
    light_dir: vec4<f32>,
    // xyz toward the sun even below the horizon, w golden-hour glow.
    sun_dir: vec4<f32>,
    // rgb the light, w haze per metre at sea level.
    light: vec4<f32>,
    // rgb the sky overhead, w exposure.
    zenith: vec4<f32>,
    // rgb the sky at the horizon, w lit-window brightness.
    horizon: vec4<f32>,
    // rgb the sky's ambient light, w unused.
    ambient: vec4<f32>,
    palette: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> g: Globals;

fn pal(i: i32) -> vec3<f32> {
    return g.palette[i].rgb;
}

// smoothstep that allows a > b (WGSL leaves that undefined).
fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// Smooth value noise in about -0.7 … 0.7, like a gradient noise's spread.
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return (mix(mix(a, b, u.x), mix(c, d, u.x), u.y) * 2.0 - 1.0) * 0.7;
}

fn seconds() -> f32 {
    return g.eye.w;
}

// The sky's colour looking along unit vector `dir` (no sun disc).
fn sky_color(dir: vec3<f32>) -> vec3<f32> {
    let up = max(dir.y, 0.0);
    let base = mix(g.horizon.rgb, g.zenith.rgb, pow(up, 0.42));
    // Below the horizon (reflections), the sea mirrors a darker horizon.
    let below = g.horizon.rgb * 0.55;
    let sky = mix(below, base, ss(-0.08, 0.02, dir.y));
    let toward = max(dot(dir, g.sun_dir.xyz), 0.0);
    let sun_up = ss(-0.12, 0.05, g.sun_dir.y);
    // Mie glow around the sun, wide and warm at golden hour.
    let glow = (pow(toward, 6.0) * 0.22 + pow(toward, 48.0) * 0.55) * sun_up;
    let warm = mix(g.light.rgb, g.horizon.rgb * 2.0, 0.3);
    return sky + warm * glow * (0.25 + g.sun_dir.w * 0.6);
}

// Aerial perspective: the colour fades toward lit air along the view ray, haze thinning with
// height, glowing warm toward the sun.
fn haze(color: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let ray = p - g.eye.xyz;
    let dist = length(ray);
    let dir = ray / max(dist, 0.001);
    let height = max((g.eye.y + p.y) * 0.5, 0.0);
    let thickness = g.light.w * exp(-height / 900.0);
    let amount = 1.0 - exp(-dist * thickness);
    let toward = max(dot(dir, g.sun_dir.xyz), 0.0);
    let air = g.horizon.rgb * 0.42 + g.ambient.rgb * 0.35;
    let tint = air + g.light.rgb * pow(toward, 8.0) * 0.16;
    return mix(color, tint, clamp(amount, 0.0, 0.92));
}

// Sun and sky light on a surface: wrapped diffuse from the light, sky ambient from above, a
// bounce from the ground. `shadow` scales the direct term.
fn lit(albedo: vec3<f32>, n: vec3<f32>, shadow: f32) -> vec3<f32> {
    let ndl = max(dot(n, g.light_dir.xyz), 0.0);
    let sky = g.ambient.rgb * (n.y * 0.35 + 0.65);
    let bounce = g.light.rgb * 0.04 * (max(-n.y, 0.0) + 0.2);
    return albedo * (g.light.rgb * ndl * shadow + sky + bounce);
}

// Schlick's Fresnel for a dielectric with reflectance `f0`.
fn fresnel(n: vec3<f32>, v: vec3<f32>, f0: f32) -> f32 {
    let c = clamp(dot(n, v), 0.0, 1.0);
    return f0 + (1.0 - f0) * pow(1.0 - c, 5.0);
}

fn view_dir(p: vec3<f32>) -> vec3<f32> {
    return normalize(g.eye.xyz - p);
}

// One travelling wave's slope at `p`: w = (kx, kz, amplitude, speed).
fn wave(p: vec2<f32>, w: vec4<f32>, t: f32) -> vec2<f32> {
    let c = cos(p.x * w.x + p.y * w.y + t * w.w) * w.z;
    return vec2<f32>(c * w.x, c * w.y);
}

// Sum of four travelling waves and their slope: the sea's normal at `p` (world xz).
fn wave_normal(p: vec2<f32>, strength: f32) -> vec3<f32> {
    let t = seconds();
    let d = wave(p, vec4<f32>(0.021, 0.013, 0.35, 0.9), t)
        + wave(p, vec4<f32>(-0.017, 0.029, 0.22, 1.25), t)
        + wave(p, vec4<f32>(0.061, -0.043, 0.07, 2.1), t)
        + wave(p, vec4<f32>(-0.093, -0.071, 0.035, 2.9), t);
    let chop = noise(vec2<f32>(p.x * 0.35 + t * 0.6, p.y * 0.35 - t * 0.4)) * 0.045;
    return normalize(vec3<f32>(-(d.x + chop) * strength, 1.0, -(d.y + chop * 0.7) * strength));
}

// Water at world point `p` with `depth` metres below it and `shore` the signed distance to land
// (negative offshore): depth colour, sky reflection, the sun's glitter, foam at the shore.
fn water(p: vec3<f32>, depth: f32, shore: f32) -> vec3<f32> {
    let v = view_dir(p);
    let dist = length(g.eye.xyz - p);
    // Waves fade with distance so far water stays calm rather than sparkling noise.
    let strength = 1.0 / (dist * 0.0006 + 1.0);
    let n = wave_normal(p.xz, strength);
    let murk = 1.0 - exp(-depth * 0.16);
    let body = mix(pal(13), pal(14), murk);
    let sun_up = ss(-0.1, 0.05, g.sun_dir.y);
    let body_lit = body * (g.ambient.rgb * 0.9 + g.light.rgb * max(g.light_dir.y, 0.0) * 0.22);
    let r = reflect(-v, n);
    let reflected = sky_color(normalize(vec3<f32>(r.x, abs(r.y), r.z)));
    let f = fresnel(n, v, 0.02);
    let h = normalize(g.light_dir.xyz + v);
    let nh = max(dot(n, h), 0.0);
    // Close up, the sun glitters on each wave; from far away the waves are below a pixel and the
    // glitter averages into a soft, dim sheen rather than a mirror's hot spot.
    let far = ss(2500.0, 20000.0, dist);
    let glitter = (pow(nh, 380.0) * 24.0 + pow(nh, 60.0) * 0.5) * (1.0 - far) + pow(nh, 12.0) * 0.04 * far;
    let spec = g.light.rgb * glitter * mix(0.25, 1.0, sun_up);
    // Foam: bands lapping at the shore, broken up by noise.
    let t = seconds();
    let lap = sin(shore * 0.9 + t * 1.6) * 0.5 + 0.5;
    let broken = noise(vec2<f32>(p.x * 0.18 + t * 0.3, p.z * 0.18)) * 0.5 + 0.5;
    let foam = ss(-9.0, -0.5, shore) * ss(0.35, 0.85, lap * broken + ss(-2.5, 0.0, shore));
    let foam_lit = (g.ambient.rgb + g.light.rgb * max(g.light_dir.y, 0.05)) * 0.75;
    let color = mix(body_lit, reflected, f) + spec;
    return mix(color, foam_lit, foam * 0.85);
}

// A position nudged toward the camera in depth (reversed-Z): roads over the terrain under them.
fn nudge(clip: vec4<f32>, amount: f32) -> vec4<f32> {
    return vec4<f32>(clip.xy, clip.z * (1.0 + amount), clip.w);
}
