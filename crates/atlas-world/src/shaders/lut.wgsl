// The atmosphere's lookup tables, each drawn as a full-screen triangle into its own texture:
// transmittance (256 × 64), multiple scattering (32 × 32), the sky seen from the eye (192 × 108),
// and the light at the ground (6 × 1).

@group(0) @binding(1) var transmittance_lut: texture_2d<f32>;
@group(0) @binding(2) var multiscatter_lut: texture_2d<f32>;
@group(0) @binding(3) var sky_lut: texture_2d<f32>;
@group(0) @binding(6) var lut_sampler: sampler;

@vertex
fn vs_lut(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return vec4<f32>(p, 0.0, 1.0);
}

fn transmittance_to_top(pos: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    if (ray_ground(pos, dir) > 0.0) {
        return vec3<f32>(0.0);
    }
    let end = ray_sphere(pos, dir, R_TOP);
    let steps = 40;
    var depth = vec3<f32>(0.0);
    var t = 0.0;
    for (var i = 0; i < steps; i++) {
        let next = (f32(i) + 0.3) / f32(steps) * end;
        let dt = next - t;
        t = next;
        let h = length(pos + dir * t) - R_GROUND;
        depth += medium(h).extinction * dt;
    }
    return exp(-depth);
}

@fragment
fn fs_transmittance(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (frag.xy - 0.5) / (TRANSMITTANCE_SIZE - 1.0);
    let mu = uv.x * 2.0 - 1.0;
    let r = mix(R_GROUND, R_TOP, uv.y);
    let pos = vec3<f32>(0.0, r, 0.0);
    let dir = vec3<f32>(sqrt(max(1.0 - mu * mu, 0.0)), mu, 0.0);
    return vec4<f32>(transmittance_to_top(pos, dir), 1.0);
}

// Sunlight reaching `pos`: the air's transmittance, and none in the Earth's shadow (the table
// itself ignores the ground, Hillaire's convention, so twilight air past the terminator is dark).
fn transmittance_at(pos: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let r = length(pos);
    let mu = dot(pos / r, sun);
    let b = dot(pos, sun);
    let closest = sqrt(max(r * r - b * b, 0.0));
    let lit = select(ss(R_GROUND - 0.01, R_GROUND + 0.02, closest), 1.0, b >= 0.0);
    return textureSampleLevel(transmittance_lut, lut_sampler, transmittance_uv(r, mu), 0.0).rgb * lit;
}

fn multiscatter_at(pos: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let r = length(pos);
    let mu = dot(pos / r, sun);
    let uv = vec2<f32>(clamp(mu * 0.5 + 0.5, 0.0, 1.0), clamp((r - R_GROUND) / (R_TOP - R_GROUND), 0.0, 1.0));
    let half_texel = 0.5 / MULTISCATTER_SIZE;
    return textureSampleLevel(multiscatter_lut, lut_sampler, half_texel + uv * (1.0 - 2.0 * half_texel), 0.0).rgb;
}

// Hillaire's multiple scattering: second-order light from 64 directions, summed as a geometric
// series of further orders.
@fragment
fn fs_multiscatter(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (frag.xy - 0.5) / (MULTISCATTER_SIZE - 1.0);
    let mu = uv.x * 2.0 - 1.0;
    let pos = vec3<f32>(0.0, mix(R_GROUND + 0.01, R_TOP - 0.01, uv.y), 0.0);
    let sun = normalize(vec3<f32>(0.0, mu, sqrt(max(1.0 - mu * mu, 0.0))));
    var total = vec3<f32>(0.0);
    var transfer = vec3<f32>(0.0);
    let n = 8;
    for (var i = 0; i < n; i++) {
        for (var j = 0; j < n; j++) {
            let theta = PI * (f32(i) + 0.5) / f32(n) * 2.0;
            let phi = acos(clamp(1.0 - 2.0 * (f32(j) + 0.5) / f32(n), -1.0, 1.0));
            let dir = vec3<f32>(cos(theta) * sin(phi), cos(phi), sin(theta) * sin(phi));
            let ground = ray_ground(pos, dir);
            let end = select(ray_sphere(pos, dir, R_TOP), ground, ground > 0.0);
            let steps = 20;
            var lum = vec3<f32>(0.0);
            var factor = vec3<f32>(0.0);
            var through = vec3<f32>(1.0);
            var t = 0.0;
            for (var k = 0; k < steps; k++) {
                let next = (f32(k) + 0.3) / f32(steps) * end;
                let dt = next - t;
                t = next;
                let at = pos + dir * t;
                let m = medium(length(at) - R_GROUND);
                let step_t = exp(-dt * m.extinction);
                let scatter = m.rayleigh + vec3<f32>(m.mie);
                let integral = (scatter - scatter * step_t) / max(m.extinction, vec3<f32>(1e-7));
                factor += through * integral;
                let in_scatter = scatter / (4.0 * PI) * transmittance_at(at, sun);
                lum += through * (in_scatter - in_scatter * step_t) / max(m.extinction, vec3<f32>(1e-7));
                through *= step_t;
            }
            if (ground > 0.0) {
                let hit = pos + dir * ground;
                let up = normalize(hit);
                lum += through * GROUND_ALBEDO / PI * max(dot(up, sun), 0.0) * transmittance_at(hit, sun);
            }
            total += lum;
            transfer += factor;
        }
    }
    let count = f32(n * n);
    total /= count;
    transfer /= count;
    return vec4<f32>(total / max(1.0 - transfer, vec3<f32>(1e-3)), 1.0);
}

// The sky from the eye along `dir`: single scattering raymarched, multiple scattering from its
// table, for a sun of unit illuminance.
fn sky_along(pos: vec3<f32>, dir: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let ground = ray_ground(pos, dir);
    let top = ray_sphere(pos, dir, R_TOP);
    if (top < 0.0) {
        return vec3<f32>(0.0);
    }
    let end = select(top, ground, ground > 0.0);
    let c = dot(dir, sun);
    let pr = rayleigh_phase(c);
    let pm = mie_phase(c);
    let steps = 32;
    var lum = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var t = 0.0;
    for (var k = 0; k < steps; k++) {
        // Steps bunch up near the eye, where the haze is.
        let f = (f32(k) + 0.3) / f32(steps);
        let next = f * f * end;
        let dt = next - t;
        t = next;
        let at = pos + dir * t;
        let m = medium(length(at) - R_GROUND);
        let step_t = exp(-dt * m.extinction);
        let sun_t = transmittance_at(at, sun);
        let single = (m.rayleigh * pr + vec3<f32>(m.mie * pm)) * sun_t;
        let multi = (m.rayleigh + vec3<f32>(m.mie)) * multiscatter_at(at, sun);
        let s = single + multi;
        lum += through * (s - s * step_t) / max(m.extinction, vec3<f32>(1e-7));
        through *= step_t;
    }
    return lum;
}

@fragment
fn fs_sky_view(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (frag.xy - 0.5) / (SKY_SIZE - 1.0);
    let pos = eye_position();
    let height = pos.y;
    let horizon = acos(clamp(sqrt(max(height * height - R_GROUND * R_GROUND, 0.0)) / height, -1.0, 1.0));
    let coord = uv.y * 2.0 - 1.0;
    let altitude = horizon - PI * 0.5 + sign(coord) * coord * coord * PI * 0.5;
    let azimuth = uv.x * 2.0 * PI - PI;
    // In a frame where the sun lies along +x' (its azimuth), as sky_uv reads it back.
    let sun = g.sun_dir.xyz;
    let sun_flat = normalize(vec3<f32>(sun.x, 0.0, sun.z) + vec3<f32>(0.0, 0.0, 1e-5));
    let right = vec3<f32>(-sun_flat.z, 0.0, sun_flat.x);
    let flat_dir = sun_flat * cos(azimuth) + right * sin(azimuth);
    let dir = normalize(flat_dir * cos(altitude) + vec3<f32>(0.0, sin(altitude), 0.0));
    return vec4<f32>(sky_along(pos, dir, normalize(sun)), 1.0);
}

fn sky_at(dir: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(sky_lut, lut_sampler, sky_uv(dir), 0.0).rgb * SUN_ILLUMINANCE;
}

// The light at the ground: the sun through the air (or the moon), the sky's irradiance on faces
// up, toward the sun and away from it, the ground's, and the horizon's radiance.
@fragment
fn fs_light(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let which = i32(frag.x);
    let pos = eye_position();
    let sun = normalize(g.sun_dir.xyz);
    let night = g.light_dir.w;
    // The sun's disc sets over about half a degree; once it is down, only the sky lights the
    // ground (the eye, high above, may still see it, but the city is in the Earth's shadow).
    let sun_up = ss(-0.005, 0.005, sun.y);
    let sunlight = transmittance_at(vec3<f32>(0.0, R_GROUND + 0.01, 0.0), sun) * SUN_ILLUMINANCE * sun_up;
    // At night the moon lights the scene (sky.holo's moonlight), and the night sky glows a little.
    // sky.holo's light is the sun's colour through twilight and the moon's only once it is dark.
    let moon = ss(0.55, 1.0, night);
    // Strong enough that the land, the tree mass and the roofs read under the moon (cool, as the
    // eye sees it in the dark), well under the street lights.
    let moonlight = g.light.rgb * moon * 0.8;
    let moon_sky = g.ambient.rgb * moon * 0.5;
    if (which == 0) {
        let moon_side = step(sun.y, -0.052);
        return vec4<f32>(mix(sunlight, moonlight, moon_side), 1.0);
    }
    if (which == 5) {
        return vec4<f32>(sky_at(normalize(vec3<f32>(-sun.x, 0.02, -sun.z) + vec3<f32>(1e-4, 0.0, 0.0))) * 0.5
            + sky_at(normalize(vec3<f32>(sun.x, 0.02, sun.z) + vec3<f32>(1e-4, 0.0, 0.0))) * 0.5 + moon_sky * 0.6, 1.0);
    }
    let sun_flat = normalize(vec3<f32>(sun.x, 0.0, sun.z) + vec3<f32>(0.0, 0.0, 1e-5));
    var normal = vec3<f32>(0.0, 1.0, 0.0);
    if (which == 2) {
        normal = sun_flat;
    }
    if (which == 3) {
        normal = -sun_flat;
    }
    // Irradiance: the sky's radiance over the upper hemisphere, cosine-weighted.
    var sum = vec3<f32>(0.0);
    let rings = 8;
    let segments = 16;
    for (var i = 0; i < rings; i++) {
        let theta = (f32(i) + 0.5) / f32(rings) * PI * 0.5;
        let d_theta = PI * 0.5 / f32(rings);
        for (var j = 0; j < segments; j++) {
            let phi = (f32(j) + 0.5) / f32(segments) * 2.0 * PI;
            let d_phi = 2.0 * PI / f32(segments);
            let dir = vec3<f32>(sin(theta) * cos(phi), cos(theta), sin(theta) * sin(phi));
            let w = max(dot(dir, normal), 0.0) * sin(theta) * d_theta * d_phi;
            sum += sky_at(dir) * w;
        }
    }
    let up_sky = sum + moon_sky * PI;
    if (which == 4) {
        // The ground: sunlight on it plus the sky's.
        return vec4<f32>(sunlight * max(sun.y, 0.0) + up_sky + moonlight * 0.6, 1.0);
    }
    return vec4<f32>(sum + moon_sky * select(PI * 0.5, PI, which == 1), 1.0);
}
