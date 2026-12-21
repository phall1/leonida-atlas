// Trees in the shadow cascades: depth only.

struct Cascade {
    m: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> cascade: Cascade;

@vertex
fn vs_tree_shadow(v: TreeIn) -> @builtin(position) vec4<f32> {
    return cascade.m * vec4<f32>(v.base + tree_local(v), 1.0);
}
