// The frame's uniforms and the small helpers every world shader shares. The time of day comes
// from sky.holo (sun and moon, night, golden hour, exposure, aerosol, window occupancy); the
// sky's radiance and the light reaching the ground come from the atmosphere's lookup tables.

struct Globals {
    view_proj: mat4x4<f32>,
    // The inverse of the view-projection seen from the eye (no translation): clip → direction.
    inv_view_proj: mat4x4<f32>,
    // xyz the eye, w seconds (wrapped) for waves and wind.
    eye: vec4<f32>,
    // xyz toward the light (the moon at night), w night (0 day … 1 night).
    light_dir: vec4<f32>,
    // xyz toward the sun even below the horizon, w golden-hour glow.
    sun_dir: vec4<f32>,
    // rgb the moonlight, w aerosol (haze density, 1 a clear day).
    light: vec4<f32>,
    // rgb the night sky overhead, w exposure.
    zenith: vec4<f32>,
    // rgb the night sky at the horizon, w lit-window brightness.
    horizon: vec4<f32>,
    // rgb the night's ambient light, w the share of windows lit at this hour.
    ambient: vec4<f32>,
    // The sun's (or moon's) shadow cascades: world → (x, y, depth) in the shadow map.
    cascades: array<mat4x4<f32>, 3>,
    // The view depth where each cascade ends, w how strong shadows are (0 none).
    splits: vec4<f32>,
    // World metres per shadow texel in each cascade, w the shadow map's size in texels.
    texel: vec4<f32>,
    // xyz the camera's forward direction, w unused.
    forward: vec4<f32>,
    // The frame's size in pixels and its inverse.
    screen: vec4<f32>,
    palette: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> g: Globals;

const PI: f32 = 3.14159265;

fn pal(i: i32) -> vec3<f32> {
    return g.palette[i].rgb;
}

// smoothstep that allows a > b (WGSL leaves that undefined).
fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn hash1(x: f32) -> f32 {
    return hash2(vec2<f32>(x, x * 0.7071 + 11.3));
}

// Smooth value noise in about -0.7 … 0.7.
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

// Value noise and its gradient (d/dx, d/dy), for bump normals.
fn noise_d(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    let v = a + (b - a) * u.x + (c - a) * u.y + (a - b - c + d) * u.x * u.y;
    let dx = du.x * ((b - a) + (a - b - c + d) * u.y);
    let dy = du.y * ((c - a) + (a - b - c + d) * u.x);
    return vec3<f32>(v * 2.0 - 1.0, dx * 2.0, dy * 2.0);
}

// Four octaves of noise, faded out where a pixel spans an octave (`px` metres per pixel).
fn fbm(p: vec2<f32>, px: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var q = p;
    var scale = 1.0;
    for (var i = 0; i < 4; i++) {
        sum += noise(q) * amp * ss(0.9, 0.3, px * scale);
        q = q * 2.03 + vec2<f32>(1.7, 9.2);
        amp *= 0.5;
        scale *= 2.03;
    }
    return sum;
}

fn seconds() -> f32 {
    return g.eye.w;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn view_dir(p: vec3<f32>) -> vec3<f32> {
    return normalize(g.eye.xyz - p);
}

// A position nudged toward the camera in depth (reversed-Z): roads over the terrain under them.
fn nudge(clip: vec4<f32>, amount: f32) -> vec4<f32> {
    return vec4<f32>(clip.xy, clip.z * (1.0 + amount), clip.w);
}
