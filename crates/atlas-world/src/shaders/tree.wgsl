// Trees and palms standing in the recorded vegetation cover (placed by trees.rs): leaves lit by
// the sun through the crown, translucent when backlit, darker deep in the crown, swaying a little
// in a steady breeze; trunks of bark.

struct TreeOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) part: vec2<f32>,
    @location(3) size: vec4<f32>,
}

@vertex
fn vs_tree(v: TreeIn) -> TreeOut {
    var local = tree_local(v);
    // Sway: the top moves most, each tree in its own phase.
    let height = max(local.y, 0.0) / (10.0 * v.size.x);
    let t = seconds() * 1.1 + v.size.z * 37.0;
    let bend = height * height * 0.18 * v.size.x;
    local += vec3<f32>(sin(t) * bend, 0.0, cos(t * 0.83) * bend * 0.6);
    var out: TreeOut;
    out.world = v.base + local;
    out.position = g.view_proj * vec4<f32>(out.world, 1.0);
    out.normal = tree_normal(v);
    out.part = v.part;
    out.size = v.size;
    return out;
}

@fragment
fn fs_tree(in: TreeOut, @builtin(front_facing) front: bool) -> Frag {
    let p = in.world;
    let v = view_dir(p);
    var n = normalize(in.normal);
    let leaf = in.part.x;
    // Kinds (trees.rs): 0 palm, 1 broadleaf, 2 cypress.
    let palm = 1.0 - step(0.5, in.size.w);
    let cypress = step(1.5, in.size.w);
    let seed = in.size.z;
    // Fronds draw from both sides.
    if (dot(n, v) < 0.0 && leaf > 0.5 && palm > 0.5) {
        n = -n;
    }
    // Leaf clumps: bumps on the crown, finer for broadleaf.
    let px = length(fwidth(p));
    let bumps = noise_d(p.xz * mix(0.9, 1.6, palm) + vec2<f32>(p.y * 0.7, seed * 17.0));
    n = normalize(n + vec3<f32>(bumps.y, bumps.x * 0.5, bumps.z) * 0.45 * leaf * ss(1.2, 0.3, px));
    // Greens from the palette's canopy, palms lighter and yellower; each tree its own shade.
    let canopy = mix(pal(2), pal(3), 0.35 + 0.5 * seed);
    let palm_green = mix(pal(3), vec3<f32>(0.11, 0.13, 0.045), 0.55);
    // Cypress: a darker, greyer olive than the hammock's oaks, its bark pale and fibrous.
    let cypress_green = mix(pal(2), vec3<f32>(0.055, 0.06, 0.035), 0.45);
    var albedo = mix(mix(canopy * 1.25, palm_green, palm), cypress_green, cypress) * mix(0.82, 1.18, fract(seed * 7.7));
    let bark = mix(mix(vec3<f32>(0.09, 0.075, 0.06), vec3<f32>(0.3, 0.27, 0.22), palm), vec3<f32>(0.22, 0.19, 0.16), cypress);
    albedo = mix(bark, albedo, leaf);
    var s = surface(albedo, mix(0.9, 0.7, leaf));
    // Deep in the crown sees little sky.
    s.ao = mix(0.75, mix(0.5, 1.0, in.part.y), leaf);
    let sh = shadow(p, n);
    var lit = light(s, p, n, v, sh);
    // Light through the leaves when the sun is behind them.
    let l = g.light_dir.xyz;
    let through = pow(max(dot(-v, l), 0.0), 4.0) * 0.6 + max(dot(-n, l), 0.0) * 0.25;
    lit.direct += sun_light() * sh * albedo * through * leaf / PI;
    return frag(finish(lit, vec3<f32>(0.0), p), in.position);
}
