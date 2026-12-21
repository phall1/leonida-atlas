// Paints the world's HDR frame into its effect slot: ambient occlusion on the ambient share of
// each pixel (the frame's alpha), bloom, exposure, AgX tone mapping (Sobotka's, in Wrensch's
// fit) with a gentle punch, a soft vignette and dither, written sRGB-encoded or linear to match
// the pass.

struct Place {
    // The slot in the pass's target, pixels: x, y, width, height.
    rect: vec4<f32>,
    // The pass's target size, then 1 when the target takes sRGB-encoded colours, then exposure.
    viewport: vec4<f32>,
    // x bloom strength, y ambient occlusion strength.
    grade: vec4<f32>,
}

@group(0) @binding(0) var<uniform> place: Place;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var filtering: sampler;
@group(0) @binding(3) var occlusion: texture_2d<f32>;
@group(0) @binding(4) var bloom: texture_2d<f32>;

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

fn agx_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn agx(color: vec3<f32>) -> vec3<f32> {
    let inset = mat3x3<f32>(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104,
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    let v = clamp(log2(max(inset * color, vec3<f32>(1e-10))), vec3<f32>(min_ev), vec3<f32>(max_ev));
    return agx_contrast((v - min_ev) / (max_ev - min_ev));
}

// The look (a little more contrast and saturation than AgX's base), then back to linear.
fn agx_finish(v: vec3<f32>) -> vec3<f32> {
    let punch = pow(max(v, vec3<f32>(0.0)), vec3<f32>(1.22));
    let l = dot(punch, vec3<f32>(0.2126, 0.7152, 0.0722));
    let looked = vec3<f32>(l) + (punch - vec3<f32>(l)) * 1.1;
    let outset = mat3x3<f32>(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116,
    );
    return pow(clamp(outset * looked, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_paint(in: PaintOut) -> @location(0) vec4<f32> {
    let src = textureSample(frame, filtering, in.uv);
    let ao = textureSample(occlusion, filtering, in.uv).x;
    let shade = mix(1.0, ao, clamp(src.a, 0.0, 1.0) * place.grade.y);
    let glow = textureSample(bloom, filtering, in.uv).rgb;
    let hdr = mix(src.rgb * shade, glow, place.grade.x) * place.viewport.w;
    let centred = in.uv - 0.5;
    let vignette = 1.0 - dot(centred, centred) * 0.35;
    var c = agx_finish(agx(hdr * vignette));
    // Dither against banding in the sky.
    let n = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    if (place.viewport.z > 0.5) {
        c = encode(c);
        c += n / 255.0;
        return vec4<f32>(c, 1.0);
    }
    let e = encode(c) + n / 255.0;
    return vec4<f32>(pow(max((e + 0.055) / 1.055, vec3<f32>(0.0)), vec3<f32>(2.4)), 1.0);
}
