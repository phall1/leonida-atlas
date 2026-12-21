// The sun's (or moon's) shadow map: depth only, one cascade at a time.

struct Cascade {
    m: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> cascade: Cascade;

@vertex
fn vs_shadow(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return cascade.m * vec4<f32>(position, 1.0);
}
