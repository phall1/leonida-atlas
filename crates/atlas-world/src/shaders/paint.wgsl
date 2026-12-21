// Paints the world's HDR frame into its effect slot: exposure, a gentle filmic grade (cool
// shadows, warm highlights), a soft vignette, then ACES filmic tone mapping (three.js's), written
// sRGB-encoded or linear to match the pass.

struct Place {
    // The slot in the pass's target, pixels: x, y, width, height.
    rect: vec4<f32>,
    // The pass's target size, then 1 when the target takes sRGB-encoded colours, then exposure.
    viewport: vec4<f32>,
}

@group(0) @binding(0) var<uniform> place: Place;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var filtering: sampler;

struct PaintOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_paint(@builtin(vertex_index) i: u32) -> PaintOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let at = (place.rect.xy + corner * place.rect.zw) / place.viewport.xy * 2.0 - 1.0;
    var out: PaintOut;
    out.position = vec4<f32>(at.x, -at.y, 0.0, 1.0);
    out.uv = corner;
    return out;
}

fn rrt_and_odt_fit(v: vec3<f32>) -> vec3<f32> {
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

fn aces(color: vec3<f32>) -> vec3<f32> {
    // sRGB => XYZ => D65_2_D60 => AP1 => RRT_SAT, as three.js's ACESFilmicToneMapping.
    let input = mat3x3<f32>(
        vec3<f32>(0.59719, 0.07600, 0.02840),
        vec3<f32>(0.35458, 0.90834, 0.13383),
        vec3<f32>(0.04823, 0.01566, 0.83777),
    );
    let output = mat3x3<f32>(
        vec3<f32>(1.60475, -0.10208, -0.00327),
        vec3<f32>(-0.53108, 1.10813, -0.07276),
        vec3<f32>(-0.07367, -0.00605, 1.07602),
    );
    let c = output * rrt_and_odt_fit(input * (color / 0.6));
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_paint(in: PaintOut) -> @location(0) vec4<f32> {
    let hdr = textureSample(frame, filtering, in.uv).rgb * place.viewport.w;
    let luma = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
    let graded = mix(hdr * vec3<f32>(0.94, 1.0, 1.07), hdr * vec3<f32>(1.06, 1.0, 0.93), smoothstep(0.05, 0.6, luma));
    let centred = in.uv - 0.5;
    let vignette = 1.0 - dot(centred, centred) * 0.55;
    let c = aces(graded * vignette);
    return vec4<f32>(select(c, encode(c), place.viewport.z > 0.5), 1.0);
}
