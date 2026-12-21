// Lighting for the world's surfaces: the sun (or moon) through the atmosphere with cascaded
// shadows, the sky's irradiance, GGX specular, aerial perspective, and the water. Every surface
// returns its radiance and, in alpha, the share of it that is ambient light, which the paint
// pass's ambient occlusion darkens.

@group(0) @binding(1) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(3) var sky_lut: texture_2d<f32>;
// 6 × 1: the sun's (or moon's) light, the sky's irradiance on an upward face, on a wall facing
// the sun, on a wall facing away, the ground's irradiance, and the horizon's radiance.
@group(0) @binding(4) var light_lut: texture_2d<f32>;
@group(0) @binding(5) var shadow_map: texture_depth_2d_array;
@group(0) @binding(6) var lut_sampler: sampler;
@group(0) @binding(7) var shadow_sampler: sampler_comparison;

fn light_texel(i: i32) -> vec3<f32> {
    return textureLoad(light_lut, vec2<i32>(i, 0), 0).rgb;
}

fn sun_light() -> vec3<f32> {
    return light_texel(0);
}

// The sky's radiance along unit vector `dir` from the eye (no sun disc). Below the horizon it is
// the horizon's, which is what the far ground and the sea's reflections fade into.
fn sky_radiance(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(vec3<f32>(dir.x, max(dir.y, 0.0), dir.z));
    let day = textureSampleLevel(sky_lut, lut_sampler, sky_uv(d), 0.0).rgb * SUN_ILLUMINANCE;
    let up = pow(max(d.y, 0.0), 0.45);
    let night = mix(g.horizon.rgb, g.zenith.rgb, up) * g.light_dir.w * 0.5;
    return day + night;
}

// Irradiance from the sky (and the ground's bounce) on a face with normal `n`.
fn sky_irradiance(n: vec3<f32>) -> vec3<f32> {
    let up = light_texel(1);
    let flat_n = vec2<f32>(n.x, n.z);
    let sun_flat = normalize(g.sun_dir.xz + vec2<f32>(1e-5, 0.0));
    let toward = dot(normalize(flat_n + vec2<f32>(1e-5, 0.0)), sun_flat) * 0.5 + 0.5;
    let side = mix(light_texel(3), light_texel(2), toward);
    let ground = light_texel(4) * 0.18;
    let y = n.y;
    let sky = select(mix(side, ground, -y), mix(side, up, y), y >= 0.0);
    return sky;
}

// How much of the sun (or moon) reaches world point `p` with normal `n`: cascaded shadow maps,
// 4 × 4 filtered, fading out past the last cascade.
fn shadow(p: vec3<f32>, n: vec3<f32>) -> f32 {
    if (g.splits.w <= 0.0) {
        return 1.0;
    }
    let depth = dot(p - g.eye.xyz, g.forward.xyz);
    var c = 0;
    if (depth > g.splits.x) {
        c = 1;
    }
    if (depth > g.splits.y) {
        c = 2;
    }
    if (depth > g.splits.z) {
        return 1.0;
    }
    let texel = g.texel[c];
    let l = g.light_dir.xyz;
    let ndl = dot(n, l);
    // Normal offset: push the lookup off the surface by a texel or two, more at grazing light.
    let offset = n * texel * (1.2 + 1.5 * (1.0 - clamp(ndl, 0.0, 1.0))) + l * texel * 0.4;
    let s = g.cascades[c] * vec4<f32>(p + offset, 1.0);
    let uv = vec2<f32>(s.x * 0.5 + 0.5, 0.5 - s.y * 0.5);
    let reference = s.z;
    let step = 1.0 / g.texel.w;
    var lit = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(i), f32(j)) * step, c, reference);
        }
    }
    lit /= 9.0;
    let fade = ss(g.splits.z * 0.8, g.splits.z, depth);
    let outside = any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0));
    return select(mix(lit, 1.0, fade), 1.0, outside);
}

// GGX microfacet specular (Smith-Schlick visibility), with `f0` the reflectance at normal.
fn ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: vec3<f32>) -> vec3<f32> {
    let h = normalize(v + l);
    let nh = max(dot(n, h), 0.0);
    let nv = max(dot(n, v), 1e-3);
    let nl = max(dot(n, l), 0.0);
    let vh = max(dot(v, h), 0.0);
    let a = max(rough * rough, 2e-3);
    let a2 = a * a;
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let d = a2 / (PI * dd * dd);
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let vis = 0.25 / ((nv * (1.0 - k) + k) * (nl * (1.0 - k) + k));
    let f = f0 + (1.0 - f0) * pow(1.0 - vh, 5.0);
    return d * vis * f * nl;
}

fn fresnel_rough(nv: f32, f0: vec3<f32>, rough: f32) -> vec3<f32> {
    let edge = max(vec3<f32>(1.0 - rough), f0);
    return f0 + (edge - f0) * pow(1.0 - clamp(nv, 0.0, 1.0), 5.0);
}

struct Surface {
    albedo: vec3<f32>,
    rough: f32,
    metal: f32,
    // Reflectance at normal incidence of a dielectric (0.04 for most things, more for coated glass).
    f0: f32,
    // Ambient occlusion baked into the surface (1 open).
    ao: f32,
    // Light it gives off.
    emit: vec3<f32>,
}

fn surface(albedo: vec3<f32>, rough: f32) -> Surface {
    var s: Surface;
    s.albedo = albedo;
    s.rough = rough;
    s.metal = 0.0;
    s.f0 = 0.04;
    s.ao = 1.0;
    s.emit = vec3<f32>(0.0);
    return s;
}

struct Lit {
    direct: vec3<f32>,
    ambient: vec3<f32>,
}

// A surface lit by the sun (or moon) with `shade` of it reaching it, and by the sky.
fn light(s: Surface, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, shade: f32) -> Lit {
    let l = g.light_dir.xyz;
    let f0 = mix(vec3<f32>(s.f0), s.albedo, s.metal);
    let diffuse = s.albedo * (1.0 - s.metal) / PI;
    let nl = max(dot(n, l), 0.0);
    let sun = sun_light() * shade;
    var out: Lit;
    out.direct = sun * (diffuse * nl + ggx(n, v, l, s.rough, f0));
    let nv = dot(n, v);
    let f = fresnel_rough(nv, f0, s.rough);
    let r = reflect(-v, n);
    // Rough surfaces reflect a blurred, dimmer sky; the horizon's when the reflection points down.
    let reflected = mix(sky_radiance(r), light_texel(5), clamp(s.rough * 1.2, 0.0, 1.0));
    let spec_occlusion = s.ao * ss(-0.25, 0.15, r.y);
    out.ambient = (diffuse * sky_irradiance(n) * (1.0 - f) + f * reflected * spec_occlusion * (1.0 - s.rough * 0.6)) * s.ao;
    return out;
}

// Aerial perspective: light from `p` dims through the air and the air's own glow is added, the
// glow being the sky's along that ray. Returns the colour seen and its transmittance.
fn aerial(color: vec3<f32>, p: vec3<f32>) -> vec4<f32> {
    let t = air_transmittance(p);
    let dir = normalize(p - g.eye.xyz);
    let air = sky_radiance(vec3<f32>(dir.x, max(dir.y, 0.0) * 0.5 + 0.01, dir.z));
    return vec4<f32>(color * t + air * (1.0 - t), luma(t));
}

// The colour a surface ends up with, and the share of it that ambient occlusion may darken.
fn finish(lit: Lit, emit: vec3<f32>, p: vec3<f32>) -> vec4<f32> {
    let seen = aerial(lit.direct + lit.ambient + emit, p);
    let ambient = luma(lit.ambient) * seen.w;
    return vec4<f32>(seen.rgb, clamp(ambient / max(luma(seen.rgb), 1e-5), 0.0, 1.0));
}

// Waves: a sum of travelling gerstner-like slopes over two octave bands, the short ones fading
// with distance so far water stays calm rather than sparkling noise. Returns the normal.
fn wave(p: vec2<f32>, dir: vec2<f32>, k: f32, amp: f32, t: f32) -> vec2<f32> {
    let speed = sqrt(9.81 / k);
    let c = cos(dot(p, dir) * k + t * speed * k) * amp * k;
    return dir * c;
}

fn wave_normal(p: vec2<f32>, dist: f32, calm: f32) -> vec3<f32> {
    let t = seconds();
    let near = 1.0 / (dist * 0.002 + 1.0) * ss(20000.0, 4000.0, dist);
    let fine = ss(900.0, 150.0, dist);
    var d = wave(p, vec2<f32>(0.8, 0.6), 0.06, 0.55, t)
        + wave(p, vec2<f32>(0.34, 0.94), 0.09, 0.35, t)
        + wave(p, vec2<f32>(0.96, -0.28), 0.13, 0.22, t);
    d = d * near;
    d += (wave(p, vec2<f32>(0.6, -0.8), 0.37, 0.06, t)
        + wave(p, vec2<f32>(-0.2, 0.98), 0.53, 0.04, t)
        + wave(p, vec2<f32>(0.91, 0.41), 0.81, 0.025, t)) * fine;
    let ripple = noise_d(p * 0.9 + vec2<f32>(t * 0.4, -t * 0.3)).yz * 0.03 * ss(250.0, 40.0, dist);
    d += ripple;
    d *= calm;
    return normalize(vec3<f32>(-d.x, 1.0, -d.y));
}

// Water at world point `p` with `depth` metres below it and `shore` the signed distance to land
// (negative offshore): the body's colour by depth, the sky's Fresnel reflection, the sun's
// glint, and foam where the waves meet the shore.
fn water(p: vec3<f32>, depth: f32, shore: f32, shade: f32) -> Lit {
    let v = view_dir(p);
    let dist = length(g.eye.xyz - p);
    // Sheltered water (near land, shallow) is calmer.
    let calm = mix(0.55, 1.0, ss(2.0, 30.0, depth));
    let n = wave_normal(p.xz, dist, calm);
    let nv = max(dot(n, v), 0.0);
    // The body: light scattered back from under the surface, turquoise over sand, navy offshore.
    let murk = 1.0 - exp(-depth * 0.12);
    let body = mix(pal(13), pal(14), murk);
    let sun = sun_light();
    let down = sun * max(g.light_dir.y, 0.0) * mix(1.0, shade, 0.7) + light_texel(1);
    // Water sends back only a few per cent of the light that enters it.
    let scatter = body * down * 0.1 / PI;
    let r = reflect(-v, n);
    let reflected = sky_radiance(vec3<f32>(r.x, abs(r.y), r.z));
    let f = 0.02 + 0.98 * pow(1.0 - nv, 5.0);
    // Glint: a rough GGX lobe for distant water, sharp near.
    let rough = mix(0.06, 0.22, ss(300.0, 8000.0, dist));
    let glint = ggx(n, v, g.light_dir.xyz, rough, vec3<f32>(0.02)) * sun * shade;
    // Foam: bands lapping at the shore, broken up by noise.
    let t = seconds();
    let lap = sin(shore * 0.9 + t * 1.3) * 0.5 + 0.5;
    let broken = noise(vec2<f32>(p.x * 0.21 + t * 0.2, p.z * 0.21)) * 0.5 + 0.5;
    let surf = ss(-7.0, -0.8, shore) * ss(0.3, 0.8, lap * broken + ss(-2.0, 0.0, shore) * 0.6);
    let foam = surf * ss(4000.0, 800.0, dist);
    let sunlit = sun * max(g.light_dir.y, 0.0) * shade;
    var out: Lit;
    out.direct = mix(glint, sunlit * 0.8 / PI, foam);
    out.ambient = mix(mix(scatter, reflected, f), light_texel(1) * 0.8 / PI, foam);
    return out;
}
