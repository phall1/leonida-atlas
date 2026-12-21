// Paints the map's frame (an sRGB texture, so samples come back linear) at the effect slot,
// inside Rune's pass. The viewport is the slot's visible part; `uv` maps it into the texture.

struct Place {
    // Texture coordinates of the viewport's top-left, and its size in texture coordinates.
    uv: vec4<f32>,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;
@group(0) @binding(2) var<uniform> place: Place;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let at = corner * 2.0 - 1.0;
    return Out(vec4<f32>(at.x, -at.y, 0.0, 1.0), place.uv.xy + corner * place.uv.zw);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

// An sRGB target (or a linear one blending linearly) takes linear colours.
@fragment
fn fs_linear(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(image, filtering, in.uv).rgb, 1.0);
}

// A target that blends in sRGB space (`srgb_blend`) takes encoded colours.
@fragment
fn fs_encoded(in: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(encode(textureSample(image, filtering, in.uv).rgb), 1.0);
}
