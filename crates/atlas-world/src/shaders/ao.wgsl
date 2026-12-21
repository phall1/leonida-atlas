// Ambient occlusion at half resolution from the frame's view depth (`frag` in lighting.wgsl) (scalable ambient obscurance in
// the manner of McGuire et al.): samples on a spiral round each pixel within a radius that grows
// with distance, so it shades the foot of a wall up close and the canyons between towers from
// afar. Then a depth-aware blur.

@group(0) @binding(1) var depth_map: texture_2d<f32>;
@group(0) @binding(2) var ao_in: texture_2d<f32>;

// 1 / tan(half the field of view): the projection's focal length.
const FOCAL: f32 = 2.1445069;
const SAMPLES: i32 = 12;

@vertex
fn vs_post(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return vec4<f32>(p, 0.0, 1.0);
}

// The view depth at full-resolution pixel `px` (0 where nothing was drawn).
fn view_z(px: vec2<i32>) -> f32 {
    let t = textureLoad(depth_map, px, 0);
    return t.x + t.y;
}

fn full_size() -> vec2<i32> {
    return vec2<i32>(textureDimensions(depth_map));
}

// The view-space position at full-resolution pixel `px` (camera looking down -z).
fn view_pos(px: vec2<i32>) -> vec3<f32> {
    let size = full_size();
    let c = clamp(px, vec2<i32>(0), size - 1);
    // Where nothing was drawn reads as infinitely far.
    let raw = view_z(c);
    let z = select(raw, 5e8, raw <= 0.0);
    let uv = (vec2<f32>(c) + 0.5) / vec2<f32>(size);
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let aspect = f32(size.x) / f32(size.y);
    return vec3<f32>(ndc.x * z * aspect / FOCAL, ndc.y * z / FOCAL, -z);
}

@fragment
fn fs_ao(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(frag.xy) * 2;
    if (view_z(clamp(px, vec2<i32>(0), full_size() - 1)) <= 0.0) {
        return vec4<f32>(1.0);
    }
    let p = view_pos(px);
    // The normal from the nearer of the neighbours on each axis.
    let r = view_pos(px + vec2<i32>(2, 0)) - p;
    let l = p - view_pos(px - vec2<i32>(2, 0));
    let u = view_pos(px + vec2<i32>(0, 2)) - p;
    let b = p - view_pos(px - vec2<i32>(0, 2));
    let dx = select(l, r, abs(r.z) < abs(l.z));
    let dy = select(b, u, abs(u.z) < abs(b.z));
    let n = normalize(cross(dy, dx));
    let z = -p.z;
    let radius = clamp(z * 0.025, 1.2, 60.0);
    let size = vec2<f32>(full_size());
    let screen_radius = radius * FOCAL * size.y * 0.5 / z;
    if (screen_radius < 1.5) {
        return vec4<f32>(1.0);
    }
    // Interleaved gradient noise turns the spiral per pixel; the blur smooths it out.
    let spin = fract(52.9829189 * fract(dot(frag.xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    var occlusion = 0.0;
    for (var i = 0; i < SAMPLES; i++) {
        let t = (f32(i) + 0.5) / f32(SAMPLES);
        let angle = t * 7.0 * 6.2831853 / 1.0 * 0.357 + spin;
        let offset = vec2<f32>(cos(angle), sin(angle)) * t * min(screen_radius, 120.0);
        let s = view_pos(px + vec2<i32>(offset));
        let v = s - p;
        let vv = dot(v, v);
        let vn = dot(v, n);
        let falloff = max(radius * radius - vv, 0.0) / (radius * radius);
        occlusion += falloff * max(vn / sqrt(vv + 1e-4) - 0.08, 0.0);
    }
    let ao = clamp(1.0 - occlusion * 1.8 / f32(SAMPLES), 0.0, 1.0);
    return vec4<f32>(ao, -p.z, 0.0, 1.0);
}

// A 4 × 4 blur that keeps to samples at about the same depth.
@fragment
fn fs_ao_blur(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(frag.xy);
    let size = vec2<i32>(textureDimensions(ao_in));
    let centre = textureLoad(ao_in, c, 0);
    var sum = 0.0;
    var weight = 0.0;
    for (var j = -2; j <= 1; j++) {
        for (var i = -2; i <= 1; i++) {
            let s = textureLoad(ao_in, clamp(c + vec2<i32>(i, j), vec2<i32>(0), size - 1), 0);
            let w = 1.0 / (1e-3 + abs(s.y - centre.y) / max(centre.y, 1.0) * 40.0);
            sum += s.x * w;
            weight += w;
        }
    }
    return vec4<f32>(sum / weight, centre.y, 0.0, 1.0);
}
