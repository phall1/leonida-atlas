// A physically based atmosphere after Hillaire, "A Scalable and Production Ready Sky and
// Atmosphere Rendering Technique" (2020): Rayleigh and Mie scattering and ozone absorption over a
// spherical Earth, kept in lookup tables (transmittance, multiple scattering, the sky as seen
// from the eye). Distances here are kilometres; the scene's metres are converted at the edges.
// The aerosol density follows the hour (sky.holo's `aerosol`): Florida's air is hazier at dawn
// and golden hour than at noon.

const R_GROUND: f32 = 6360.0;
const R_TOP: f32 = 6460.0;
const RAYLEIGH: vec3<f32> = vec3<f32>(5.802e-3, 13.558e-3, 33.1e-3);
const RAYLEIGH_H: f32 = 8.0;
const MIE_SCATTER: f32 = 3.996e-3;
const MIE_EXTINCT: f32 = 4.44e-3;
const MIE_H: f32 = 1.2;
const MIE_G: f32 = 0.8;
const OZONE: vec3<f32> = vec3<f32>(0.65e-3, 1.881e-3, 0.085e-3);
const GROUND_ALBEDO: vec3<f32> = vec3<f32>(0.3, 0.3, 0.3);
// The sun's illuminance at the top of the atmosphere, in the frame's units.
const SUN_ILLUMINANCE: f32 = 9.0;

const TRANSMITTANCE_SIZE: vec2<f32> = vec2<f32>(256.0, 64.0);
const MULTISCATTER_SIZE: vec2<f32> = vec2<f32>(32.0, 32.0);
const SKY_SIZE: vec2<f32> = vec2<f32>(192.0, 108.0);

fn aerosol() -> f32 {
    return max(g.light.w, 0.1);
}

struct Medium {
    rayleigh: vec3<f32>,
    mie: f32,
    extinction: vec3<f32>,
}

fn medium(h: f32) -> Medium {
    let height = max(h, 0.0);
    let r = exp(-height / RAYLEIGH_H);
    let m = exp(-height / MIE_H) * aerosol();
    let o = max(0.0, 1.0 - abs(height - 25.0) / 15.0);
    var out: Medium;
    out.rayleigh = RAYLEIGH * r;
    out.mie = MIE_SCATTER * m;
    out.extinction = RAYLEIGH * r + vec3<f32>(MIE_EXTINCT * m) + OZONE * o;
    return out;
}

fn rayleigh_phase(c: f32) -> f32 {
    return 3.0 * (1.0 + c * c) / (16.0 * PI);
}

// Cornette-Shanks.
fn mie_phase(c: f32) -> f32 {
    let g2 = MIE_G * MIE_G;
    let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
    return k * (1.0 + c * c) / pow(max(1.0 + g2 - 2.0 * MIE_G * c, 1e-4), 1.5);
}

// Distance along `rd` from `ro` to the sphere of radius `r` round the planet's centre: the far
// side when inside it, the near side when outside, -1 when the ray misses.
fn ray_sphere(ro: vec3<f32>, rd: vec3<f32>, r: f32) -> f32 {
    let b = dot(ro, rd);
    let c = dot(ro, ro) - r * r;
    let d = b * b - c;
    if (d < 0.0) {
        return -1.0;
    }
    let s = sqrt(d);
    let near = -b - s;
    let far = -b + s;
    if (near > 0.0) {
        return near;
    }
    if (far > 0.0) {
        return far;
    }
    return -1.0;
}

// The ground ahead of `ro` along `rd`, -1 when the ray misses it.
fn ray_ground(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    let b = dot(ro, rd);
    let c = dot(ro, ro) - R_GROUND * R_GROUND;
    let d = b * b - c;
    if (d < 0.0) {
        return -1.0;
    }
    let near = -b - sqrt(d);
    return select(-1.0, near, near > 0.0);
}

// The transmittance table: u the cosine of the sun's zenith angle, v the height.
fn transmittance_uv(r: f32, mu: f32) -> vec2<f32> {
    let u = clamp(mu * 0.5 + 0.5, 0.0, 1.0);
    let v = clamp((r - R_GROUND) / (R_TOP - R_GROUND), 0.0, 1.0);
    let half_texel = 0.5 / TRANSMITTANCE_SIZE;
    return half_texel + vec2<f32>(u, v) * (1.0 - 2.0 * half_texel);
}

// The eye in the atmosphere's frame: kilometres from the planet's centre, straight up.
fn eye_position() -> vec3<f32> {
    return vec3<f32>(0.0, R_GROUND + clamp(g.eye.y * 0.001, 0.002, 60.0), 0.0);
}

// The sky-view table's coordinates for direction `dir` seen from the eye: u the azimuth round
// from the sun, v the elevation, packed toward the horizon (Hillaire's mapping).
//
// The table's middle row is the planet's horizon, a little below level (the dip, about a degree
// from a kilometre up). The scene is flat and its sea meets the sky at level, so elevations are
// stretched to put the planet's horizon at level: the sky then meets the sea and the fog with no
// band of the ground-facing rows (dark, unlit air) between them.
fn sky_uv(dir: vec3<f32>) -> vec2<f32> {
    let height = eye_position().y;
    let horizon = acos(clamp(sqrt(max(height * height - R_GROUND * R_GROUND, 0.0)) / height, -1.0, 1.0));
    let dip = PI * 0.5 - horizon;
    let elevation = asin(clamp(dir.y, -1.0, 1.0));
    let altitude = elevation * (PI * 0.5 + dip) / (PI * 0.5);
    let sun = g.sun_dir.xyz;
    let sun_flat = normalize(vec3<f32>(sun.x, 0.0, sun.z) + vec3<f32>(0.0, 0.0, 1e-5));
    let right = vec3<f32>(-sun_flat.z, 0.0, sun_flat.x);
    let flat_dir = vec3<f32>(dir.x, 0.0, dir.z);
    let azimuth = atan2(dot(flat_dir, right), dot(flat_dir, sun_flat)) + PI;
    // At and above level, never blend in the first row under the horizon (rays that end on the
    // ground).
    let v = max(0.5 + 0.5 * sign(altitude) * sqrt(abs(altitude) * 2.0 / PI), ceil(SKY_SIZE.y * 0.5) / (SKY_SIZE.y - 1.0));
    let half_texel = 0.5 / SKY_SIZE;
    return half_texel + vec2<f32>(azimuth / (2.0 * PI), v) * (1.0 - 2.0 * half_texel);
}

// Optical depth (km) along a straight path `d_km` long from height h0 to h1 (km) through air
// falling off with scale height `scale`.
fn path_depth(d_km: f32, h0: f32, h1: f32, scale: f32) -> f32 {
    let a = exp(-max(h0, 0.0) / scale);
    let b = exp(-max(h1, 0.0) / scale);
    let dh = h1 - h0;
    if (abs(dh) < 1e-3) {
        return d_km * 0.5 * (a + b);
    }
    return d_km * scale * (a - b) / dh;
}

// Transmittance between the eye and scene point `p` (metres).
fn air_transmittance(p: vec3<f32>) -> vec3<f32> {
    let d = length(p - g.eye.xyz) * 0.001;
    let h0 = g.eye.y * 0.001;
    let h1 = p.y * 0.001;
    let r = path_depth(d, h0, h1, RAYLEIGH_H);
    let m = path_depth(d, h0, h1, MIE_H) * aerosol();
    return exp(-(RAYLEIGH * r + vec3<f32>(MIE_EXTINCT * m)));
}
