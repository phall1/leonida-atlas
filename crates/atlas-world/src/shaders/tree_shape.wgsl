// A tree instance's transform: the reference shape scaled, stretched and turned about its trunk
// by the instance's own numbers (shared by the tree and its shadow).

struct TreeIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) part: vec2<f32>,
    @location(3) base: vec3<f32>,
    @location(4) size: vec4<f32>,
}

fn tree_turn(size: vec4<f32>) -> vec2<f32> {
    let a = size.z * 6.2831853;
    return vec2<f32>(cos(a), sin(a));
}

fn tree_local(v: TreeIn) -> vec3<f32> {
    let cs = tree_turn(v.size);
    let p = v.position * vec3<f32>(v.size.x, v.size.x * v.size.y, v.size.x);
    return vec3<f32>(p.x * cs.x - p.z * cs.y, p.y, p.x * cs.y + p.z * cs.x);
}

fn tree_normal(v: TreeIn) -> vec3<f32> {
    let cs = tree_turn(v.size);
    let n = v.normal / vec3<f32>(1.0, max(v.size.y, 0.1), 1.0);
    return normalize(vec3<f32>(n.x * cs.x - n.z * cs.y, n.y, n.x * cs.y + n.z * cs.x));
}
