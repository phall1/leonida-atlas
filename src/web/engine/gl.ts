/**
 * The WebGL2 renderer: water, land and cover (lit by the relief), roads and
 * coast as anti-aliased round-capped lines, places as blips and dots, and
 * stalks under raised places when the map is tilted. A handful of draw calls
 * per frame; all geometry stays on the GPU.
 */

import { rgb01 } from "../../theme/color.ts"
import type { Camera } from "./camera.ts"

/**
 * Zoom from which each tier of places shows. The island view (zoom 11.3 on a
 * phone, 11.9 on a desktop) shows none: highlights arrive at a region's view.
 */
export const TIER_ZOOM = [12.2, 12.6, 13.2, 14.4] as const
/** Highlights turn from dots into glyph blips here, a district's view. */
const ICON_ZOOM = 13.0
const tierMinZoom = `tier == 0u ? ${TIER_ZOOM[0].toFixed(1)} : tier == 1u ? ${TIER_ZOOM[1].toFixed(1)} : tier == 2u ? ${TIER_ZOOM[2].toFixed(1)} : ${TIER_ZOOM[3].toFixed(1)}`

const HEAD = `#version 300 es
precision highp float;
precision highp int;
`

/** Shared vertex helpers: ground height from the heightfield, and fog by distance. */
const TERRAIN = `
uniform sampler2D u_height;
uniform vec4 u_hgrid; // minX, minY, 1 / width in metres, 1 / height in metres
uniform float u_hmax;
uniform float u_zs;   // height exaggeration (0 when looking straight down)
vec4 terrainAt(vec2 p) { return texture(u_height, (p - u_hgrid.xy) * u_hgrid.zw); }
float groundAt(vec2 p) { return terrainAt(p).r * u_hmax; }
`

const FILL_VS = HEAD + TERRAIN + `
in vec2 a_pos;
uniform mat4 u_vp;
uniform float u_q;
out vec2 v_world;
out float v_w;
void main() {
  vec2 p = a_pos * u_q;
  v_world = p;
  gl_Position = u_vp * vec4(p, groundAt(p) * u_zs, 1.0);
  v_w = gl_Position.w;
}`

const FILL_FS = HEAD + TERRAIN + `
in vec2 v_world;
in float v_w;
uniform vec3 u_color;
uniform vec3 u_fogColor;
uniform vec2 u_fog; // start, end (clip w)
uniform float u_relief;
uniform float u_alpha;
uniform vec2 u_shade; // ambient, diffuse (the theme's relief lighting)
out vec4 o;
void main() {
  // One fetch: the slope across two cells is baked into green and blue (see setHeight).
  vec2 slope = (terrainAt(v_world).gb - 0.5) * 2.0 * u_hmax;
  vec3 n = normalize(vec3(-slope * u_relief, 200.0));
  float light = dot(n, normalize(vec3(-0.55, 0.65, 0.9)));
  vec3 c = u_color * (u_shade.x + u_shade.y * light);
  float fog = smoothstep(u_fog.x, u_fog.y, v_w);
  o = vec4(mix(c, u_fogColor, fog), 1.0) * u_alpha;
}`

/**
 * The sea: a ground plane under the land, shaded by how near the coast is
 * (a blurred land mask, made once on the GPU, see buildShore): deep water
 * offshore, lighter shallows near land and a soft glow along the shoreline.
 */
const WATER_VS = HEAD + `
uniform mat4 u_vp;
uniform vec4 u_extent; // minX, minY, maxX, maxY in metres
out vec2 v_world;
out float v_w;
void main() {
  int i = gl_VertexID;
  vec2 p = vec2(i == 1 || i == 2 || i == 4 ? u_extent.z : u_extent.x, i >= 2 && i != 3 ? u_extent.w : u_extent.y);
  v_world = p;
  gl_Position = u_vp * vec4(p, 0.0, 1.0);
  v_w = gl_Position.w;
}`

const WATER_FS = HEAD + `
in vec2 v_world;
in float v_w;
uniform sampler2D u_shore;
uniform vec4 u_sbox; // minX, minY, 1 / width, 1 / height
uniform vec3 u_color;
uniform vec3 u_shallows;
uniform vec3 u_shoreline;
uniform float u_shoreStrength;
uniform vec3 u_fogColor;
uniform vec2 u_fog;
uniform vec2 u_vs;
out vec4 o;
void main() {
  vec2 st = (v_world - u_sbox.xy) * u_sbox.zw;
  vec2 near = all(greaterThan(st, vec2(0.0))) && all(lessThan(st, vec2(1.0))) ? texture(u_shore, st).rg : vec2(0.0);
  vec2 q = gl_FragCoord.xy / u_vs - vec2(0.5, 0.45);
  float vignette = 1.0 - dot(q, q) * 0.9;
  vec3 deep = u_color * (0.78 + 0.3 * vignette);
  vec3 shallow = mix(u_color, u_shallows, 0.6);
  vec3 c = mix(deep, shallow, smoothstep(0.0, 0.55, near.g) * 0.75);
  c += u_shoreline * smoothstep(0.04, 0.5, near.r) * u_shoreStrength;
  float fog = smoothstep(u_fog.x, u_fog.y, v_w);
  o = vec4(mix(c, u_fogColor, fog), 1.0);
}`

/** Writes the land mask for the shore field: land is 1, sea 0, in the field's box. */
const MASK_VS = HEAD + `
in vec2 a_pos;
uniform float u_q;
uniform vec4 u_sbox;
void main() { gl_Position = vec4((a_pos * u_q - u_sbox.xy) * u_sbox.zw * 2.0 - 1.0, 0.0, 1.0); }`

const MASK_FS = HEAD + `
out vec4 o;
void main() { o = vec4(1.0); }`

/** One axis of two Gaussian blurs at once: red narrow (the shoreline), green wide (the shallows). */
const BLUR_FS = HEAD + `
uniform sampler2D u_src;
uniform vec2 u_dir;
uniform float u_second;
out vec4 o;
void main() {
  vec2 uv = gl_FragCoord.xy * abs(u_dir.x + u_dir.y);
  float n = 0.0, w = 0.0, nw = 0.0, ww = 0.0;
  for (int i = -28; i <= 28; i++) {
    float x = float(i);
    vec4 t = texture(u_src, uv + u_dir * x);
    float a = exp(-x * x / 4.5);
    float b = exp(-x * x / 162.0);
    n += t.r * a; nw += a;
    w += mix(t.r, t.g, u_second) * b; ww += b;
  }
  o = vec4(n / nw, w / ww, 0.0, 1.0);
}`

/**
 * Lines and places are quads of six vertices (two triangles) carrying their
 * whole segment or place, not instances: instancing a 4-vertex quad is slow
 * on software rasterisers and some mobile GPUs. VID is the quad corner, 0-3.
 */
const CORNER = `
int quadCorner(int i) { return i < 3 ? i : i == 3 ? 1 : i == 4 ? 3 : 2; }
#define VID quadCorner(gl_VertexID % 6)
`

const LINE_VS = HEAD + CORNER + `
in vec3 a_a;
in vec3 a_b;
uniform mat4 u_vp;
uniform vec2 u_vs;   // drawing buffer size
uniform float u_w;   // width in device pixels
uniform float u_q;
uniform float u_zs;
uniform float u_zlift; // metres added to every height (lines over the ground)
out vec2 v_p;
flat out vec2 v_a;
flat out vec2 v_b;
out float v_w;
void main() {
  if (a_a.x < -32000.0 || a_b.x < -32000.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  vec4 ca = u_vp * vec4(a_a.xy * u_q, (a_a.z * 0.1 + u_zlift) * u_zs, 1.0);
  vec4 cb = u_vp * vec4(a_b.xy * u_q, (a_b.z * 0.1 + u_zlift) * u_zs, 1.0);
  float eps = 0.5;
  if (ca.w < eps && cb.w < eps) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  if (ca.w < eps) ca = mix(ca, cb, (eps - ca.w) / (cb.w - ca.w));
  if (cb.w < eps) cb = mix(cb, ca, (eps - cb.w) / (ca.w - cb.w));
  vec2 sa = (ca.xy / ca.w * 0.5 + 0.5) * u_vs;
  vec2 sb = (cb.xy / cb.w * 0.5 + 0.5) * u_vs;
  vec2 d = sb - sa;
  float len = length(d);
  vec2 dir = len > 1e-4 ? d / len : vec2(1.0, 0.0);
  vec2 nrm = vec2(-dir.y, dir.x);
  float r = u_w * 0.5 + 1.0;
  float along = VID >= 2 ? 1.0 : 0.0;
  float side = (VID == 0 || VID == 2) ? -1.0 : 1.0;
  vec2 p = mix(sa, sb, along) + dir * (along * 2.0 - 1.0) * r + nrm * side * r;
  v_p = p; v_a = sa; v_b = sb;
  v_w = mix(ca.w, cb.w, along);
  gl_Position = vec4(p / u_vs * 2.0 - 1.0, 0.0, 1.0);
}`

const LINE_FS = HEAD + `
in vec2 v_p;
flat in vec2 v_a;
flat in vec2 v_b;
in float v_w;
uniform float u_w;
uniform vec4 u_color; // premultiplied
uniform vec3 u_fogColor;
uniform vec2 u_fog;
uniform float u_dash; // dash period in device pixels, 0 for solid
out vec4 o;
void main() {
  vec2 ab = v_b - v_a;
  float l2 = dot(ab, ab);
  float t = l2 > 0.0 ? clamp(dot(v_p - v_a, ab) / l2, 0.0, 1.0) : 0.0;
  float dist = length(v_p - (v_a + ab * t));
  float a = clamp(u_w * 0.5 - dist + 0.5, 0.0, 1.0);
  if (u_dash > 0.0 && fract(t * sqrt(l2) / u_dash) > 0.55) a = 0.0;
  if (a <= 0.0) discard;
  float fog = smoothstep(u_fog.x, u_fog.y, v_w);
  vec3 c = mix(u_color.rgb / max(u_color.a, 1e-4), u_fogColor, fog);
  o = vec4(c, 1.0) * u_color.a * a;
}`

const DOT_VS = HEAD + CORNER + TERRAIN + `
in vec3 a_pos;
in uvec2 a_attr;
in uvec2 a_state;
uniform mat4 u_vp;
uniform vec2 u_vs;
uniform float u_dpr;
uniform float u_q;
uniform float u_zoom;
uniform uint u_mask;
uniform uint u_early;
uniform vec3 u_colors[32];
uniform float u_dim;
uniform float u_glyphCols;
uniform float u_dist;
out vec2 v_uv;
out vec3 v_color;
out float v_alpha;
out float v_aa;
flat out vec2 v_cell;
flat out float v_icon;
void main() {
  uint layer = a_attr.x & 255u;
  uint tier = a_attr.x >> 8u;
  vec4 c = u_vp * vec4(a_pos.xy * u_q, a_pos.z * 0.1 * u_zs, 1.0);
  if (c.w < 0.5 || ((u_mask >> layer) & 1u) == 0u || (a_state.x & 2u) == 2u) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  // Tilted, the far side of the map is further away: detail follows each place's own zoom.
  float zoom = u_zoom - log2(max(c.w / u_dist, 0.05));
  // The island view stays calm: no places until a region's view, except the
  // highlights of the few layers the player narrowed the map to (u_early).
  bool early = tier <= 1u && ((u_early >> layer) & 1u) == 1u;
  float minz = early ? 0.0 : ${tierMinZoom};
  float fade = clamp((zoom - minz) / 0.7, 0.0, 1.0);
  if (fade <= 0.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  bool found = (a_state.x & 1u) == 1u;
  // Highlights are small dots, then line-glyph blips from ICON_ZOOM, a district's view.
  float icon = ((tier == 0u && zoom > ${ICON_ZOOM.toFixed(1)}) || zoom > 15.6) ? 1.0 : 0.0;
  float r = tier == 0u ? (icon > 0.5 ? mix(7.5, 12.5, clamp((zoom - ${ICON_ZOOM.toFixed(1)}) / 3.5, 0.0, 1.0)) : mix(2.6, 4.4, clamp((zoom - 9.5) / 2.5, 0.0, 1.0)))
    : icon > 0.5 ? mix(8.0, 11.0, clamp((zoom - 15.6) / 2.5, 0.0, 1.0))
    : mix(2.2, 5.0, clamp((zoom - 12.6) / 3.0, 0.0, 1.0));
  vec2 corner = vec2(VID % 2 == 0 ? -1.0 : 1.0, VID < 2 ? -1.0 : 1.0);
  float span = (r + 4.0) * u_dpr;
  c.xy += corner * span / u_vs * 2.0 * c.w;
  gl_Position = c;
  v_uv = corner * (r + 4.0) / r;
  v_aa = 1.4 / (r * u_dpr);
  v_color = u_colors[layer];
  // Detail dots (below the highlights) stay low-contrast: a density, not a field of marks.
  float quiet = icon < 0.5 && tier > 0u ? 0.7 : 1.0;
  v_alpha = fade * quiet * (found ? 0.28 : 1.0) * u_dim;
  v_icon = icon;
  float g = float(a_state.y);
  v_cell = vec2(mod(g, u_glyphCols), floor(g / u_glyphCols));
}`

const DOT_FS = HEAD + `
in vec2 v_uv;
in vec3 v_color;
in float v_alpha;
in float v_aa;
flat in vec2 v_cell;
flat in float v_icon;
uniform sampler2D u_glyphs;
uniform float u_glyphCols;
uniform vec3 u_plate; // a blip's plate (the theme's)
uniform vec3 u_edge;  // a dot's edge
out vec4 o;
void main() {
  float d = length(v_uv);
  float R = 0.92;
  float disc = 1.0 - smoothstep(R - v_aa, R + v_aa, d);
  vec3 fill;
  if (v_icon > 0.5) {
    // A dark plate with a thin rim and a line glyph, both in the layer's muted tone.
    float rim = smoothstep(R - 0.11 - v_aa, R - 0.11 + v_aa, d);
    fill = mix(u_plate, v_color, rim * 0.7);
    vec2 uv = (v_cell + (v_uv * vec2(1.0, -1.0) / R * 0.5 + 0.5)) / u_glyphCols;
    float g = d < R ? texture(u_glyphs, uv).a : 0.0;
    fill = mix(fill, v_color, g);
  } else {
    // A small dot of the tone with an edge (dark at night), so it reads on roads.
    float edge = smoothstep(R - 0.3 - v_aa, R - 0.3 + v_aa, d);
    fill = mix(v_color, u_edge, edge * 0.85);
  }
  o = vec4(fill, 1.0) * disc * v_alpha;
}`

const STALK_VS = HEAD + CORNER + TERRAIN + `
in vec3 a_pos;
in uvec2 a_attr;
uniform mat4 u_vp;
uniform vec2 u_vs;
uniform float u_dpr;
uniform float u_q;
uniform float u_zoom;
uniform uint u_mask;
uniform uint u_early;
uniform vec3 u_colors[32];
out vec3 v_color;
out float v_t;
void main() {
  uint layer = a_attr.x & 255u;
  uint tier = a_attr.x >> 8u;
  bool early = tier <= 1u && ((u_early >> layer) & 1u) == 1u;
  float minz = early ? 0.0 : ${tierMinZoom};
  vec2 p = a_pos.xy * u_q;
  float top = a_pos.z * 0.1 * u_zs;
  float ground = groundAt(p) * u_zs;
  if (((u_mask >> layer) & 1u) == 0u || u_zoom < minz || top - ground < 2.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  float up = VID >= 2 ? 1.0 : 0.0;
  vec4 c = u_vp * vec4(p, mix(ground, top, up), 1.0);
  float side = VID % 2 == 0 ? -1.0 : 1.0;
  c.x += side * 0.75 * u_dpr / u_vs.x * 2.0 * c.w;
  gl_Position = c;
  v_color = u_colors[layer];
  v_t = up;
}`

const STALK_FS = HEAD + `
in vec3 v_color;
in float v_t;
uniform float u_alpha;
out vec4 o;
void main() { o = vec4(v_color, 1.0) * (0.15 + 0.55 * v_t) * u_alpha; }`

const BG_VS = HEAD + `
out vec2 v_uv;
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  v_uv = p * 0.5 + 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}`

/** Draws the reduced-resolution frame (while moving, on a slow device) up to the canvas. */
const BLIT_FS = HEAD + `
in vec2 v_uv;
uniform sampler2D u_src;
out vec4 o;
void main() { o = texture(u_src, v_uv); }`

const BG_FS = HEAD + `
in vec2 v_uv;
uniform vec3 u_color;
uniform vec3 u_horizon;
uniform float u_tilt;
out vec4 o;
void main() {
  vec2 q = v_uv - vec2(0.5, 0.55);
  float vignette = 1.0 - dot(q, q) * 0.9;
  vec3 c = u_color * (0.82 + 0.3 * vignette);
  c += u_horizon * u_tilt * smoothstep(0.4, 1.0, v_uv.y);
  o = vec4(c, 1.0);
}`

type Program = { readonly program: WebGLProgram; readonly u: Record<string, WebGLUniformLocation | null>; readonly a: Record<string, number> }

/** Fixed attribute slots, bound before linking, so buffers can be set up while shaders still compile. */
const ATTRIBUTES: Record<string, number> = { a_pos: 0, a_a: 0, a_b: 1, a_attr: 1, a_state: 2 }

/**
 * Starts compiling every program and returns them with their uniforms still
 * empty, plus `finish`, which fills those in once the GPU is done. Status
 * queries wait for the GPU; with KHR_parallel_shader_compile `finish` asks
 * without waiting and returns false until then, so start-up never blocks.
 */
const compileAll = <K extends string>(gl: WebGL2RenderingContext, sources: Record<K, readonly [string, string]>) => {
  const parallel = gl.getExtension("KHR_parallel_shader_compile")
  const shader = (type: number, src: string) => {
    const s = gl.createShader(type)!
    gl.shaderSource(s, src)
    gl.compileShader(s)
    return s
  }
  const programs = {} as Record<K, Program>
  const linked = (Object.entries(sources) as Array<[K, readonly [string, string]]>).map(([key, [vs, fs]]) => {
    const program = gl.createProgram()!
    const shaders = [shader(gl.VERTEX_SHADER, vs), shader(gl.FRAGMENT_SHADER, fs)]
    for (const s of shaders) gl.attachShader(program, s)
    for (const [name, slot] of Object.entries(ATTRIBUTES)) gl.bindAttribLocation(program, slot, name)
    gl.linkProgram(program)
    programs[key] = { program, u: {}, a: ATTRIBUTES }
    return { program, shaders }
  })
  const finish = () => {
    if (parallel && !linked.every(({ program }) => gl.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR))) return false
    for (const { program, shaders } of linked) {
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        throw new Error(shaders.map((s) => gl.getShaderInfoLog(s)).join("\n") + (gl.getProgramInfoLog(program) ?? "link"))
      }
    }
    for (const p of Object.values<Program>(programs)) {
      for (let i = 0; i < gl.getProgramParameter(p.program, gl.ACTIVE_UNIFORMS); i++) {
        const name = gl.getActiveUniform(p.program, i)!.name.replace(/\[0\]$/, "")
        p.u[name] = gl.getUniformLocation(p.program, name)
      }
    }
    return true
  }
  return { programs, finish }
}

/**
 * Int16 [x, y, z] to [x, y, z, 0]: GPUs (Metal, Vulkan, so ANGLE everywhere) want 4-byte aligned vertex
 * strides and offsets, or the driver converts the whole buffer on every draw.
 */
const pad4 = (src: Int16Array) => {
  const out = new Int16Array((src.length / 3) * 4)
  for (let i = 0, j = 0; i < src.length; i += 3, j += 4) {
    out[j] = src[i]!
    out[j + 1] = src[i + 1]!
    out[j + 2] = src[i + 2]!
  }
  return out
}

/** Each item (`width` values) repeated for the six vertices of its quad. */
const six = <T extends Int16Array | Uint16Array | Uint8Array>(src: T, width: number): T => {
  const out = new (src.constructor as { new (n: number): T })(src.length * 6)
  for (let i = 0, n = src.length / width; i < n; i++) {
    const item = src.subarray(i * width, i * width + width)
    for (let v = 0; v < 6; v++) out.set(item, (i * 6 + v) * width)
  }
  return out
}

/**
 * A line stream (Int16 [x, y, z] with break vertices) as six vertices per
 * segment, each [ax, ay, az, 0, bx, by, bz, 0]; segment k joins vertex k to
 * k + 1, so stream ranges map straight to vertex ranges.
 */
const segments = (src: Int16Array) => {
  const n = Math.max(0, src.length / 3 - 1)
  const out = new Int16Array(n * 6 * 8)
  for (let k = 0; k < n; k++) {
    for (let v = 0; v < 6; v++) {
      const o = (k * 6 + v) * 8
      out[o] = src[k * 3]!
      out[o + 1] = src[k * 3 + 1]!
      out[o + 2] = src[k * 3 + 2]!
      out[o + 4] = src[k * 3 + 3]!
      out[o + 5] = src[k * 3 + 4]!
      out[o + 6] = src[k * 3 + 5]!
    }
  }
  return out
}

/** A theme colour (`#rrggbb`, `rgb()`, `rgba()`) as 0-1 channels. */
export const rgb = rgb01

/** A triangle mesh: Int16 positions and indices, with named index ranges. */
export type Mesh = { readonly vao: WebGLVertexArrayObject; readonly type: number; readonly count: number }
/** A line stream: one buffer of Int16 [x, y, z] vertices with break vertices. */
export type Lines = { readonly buffer: WebGLBuffer; readonly vao: WebGLVertexArrayObject }
/** A set of places: positions, attributes and a per-place state the app can change (found, glyph). */
export type PlaceSet = {
  readonly dots: WebGLVertexArrayObject
  readonly stalks: WebGLVertexArrayObject
  readonly pos: WebGLBuffer
  readonly attr: WebGLBuffer
  readonly state: WebGLBuffer
  readonly count: number
}
/** Runs of places to draw: [first, count]. */
export type Ranges = ReadonlyArray<readonly [number, number]>

/** Everything the engine draws with, from the theme (src/web/mapStyle.ts). Colours are theme colours. */
export type Style = {
  readonly water: string
  readonly land: string
  readonly cover: Record<string, string>
  /** The sea near land, and the light along the shoreline. */
  readonly shallows: string
  readonly shoreline: string
  readonly shorelineStrength: number
  /** Added at the horizon when tilted; the colour of distance. */
  readonly horizon: string
  readonly fog: string
  /** Relief lighting of land and cover. */
  readonly shading: { readonly ambient: number; readonly diffuse: number }
  readonly lines: Record<string, LineStyle>
  readonly route: { readonly color: string; readonly casing: string }
  /** A layer's tone (by the pack's `tone`) to its colour. */
  readonly tones: Readonly<Record<string, string>>
  readonly places: { readonly plate: string; readonly edge: string; readonly rim: string; readonly shadow: string; readonly selection: string }
  /** What the player asked for (results, "you"), and text on it. */
  readonly signal: string
  readonly onSignal: string
  readonly labels: Readonly<Record<"city" | "area" | "minor" | "place" | "result", { readonly color: string; readonly halo: string }>>
  readonly fonts: { readonly display: string; readonly text: string }
  /** Glyph stroke on the map, in glyph units. */
  readonly glyphStroke: number
}

/**
 * A class of line. Widths are CSS pixels by zoom. A casing is drawn under
 * every fill (all classes), `width` px wider, fading in at its zoom; a glow
 * is a faint wide stroke under the fill.
 */
export type LineStyle = {
  readonly color: string
  readonly alpha: number
  readonly width: (zoom: number) => number
  readonly minZoom: number
  readonly dash?: number
  readonly lift?: number
  readonly casing?: { readonly color: string; readonly width: number; readonly minZoom: number }
  readonly glow?: { readonly alpha: number; readonly width: number; readonly minZoom: number }
}

export type Frame = {
  readonly camera: Camera
  readonly dpr: number
  /** 0 straight down, 1 fully tilted: drives height exaggeration and fog. */
  readonly tilt: number
  readonly mask: number
  /** Layers whose highlights show from the island view (bit per layer). */
  readonly early: number
  readonly dim: number
}

export class Renderer {
  readonly gl: WebGL2RenderingContext
  private finish: () => boolean
  private compiled = false
  /** Whether the shaders are ready to draw with; asks without blocking where the browser allows. */
  ready() {
    if (!this.compiled) this.compiled = this.finish()
    return this.compiled
  }
  private readonly fill: Program
  private readonly line: Program
  private readonly dot: Program
  private readonly stalk: Program
  private readonly bg: Program
  private readonly water: Program
  private readonly mask: Program
  private readonly blur: Program
  private readonly blit: Program
  /** The size being drawn to: the canvas, or the reduced target while moving. */
  private vw = 1
  private vh = 1
  private low: { fbo: WebGLFramebuffer; tex: WebGLTexture; w: number; h: number } | null = null
  private lowOn = false
  private shoreTex: WebGLTexture | null = null
  private shoreBox = [0, 0, 1, 1]
  private heightTex: WebGLTexture | null = null
  private height = { minX: 0, minY: 0, w: 1, h: 1, cell: 1, max: 1 }
  private glyphTex: WebGLTexture | null = null
  private glyphCols = 8
  private colors = new Float32Array(96)
  quant = 0.5

  constructor(readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, depth: false, stencil: false, premultipliedAlpha: true, powerPreference: "high-performance", preserveDrawingBuffer: false })
    if (!gl) throw new Error("WebGL2 unavailable")
    this.gl = gl
    const { programs: p, finish } = compileAll(gl, {
      fill: [FILL_VS, FILL_FS],
      line: [LINE_VS, LINE_FS],
      dot: [DOT_VS, DOT_FS],
      stalk: [STALK_VS, STALK_FS],
      bg: [BG_VS, BG_FS],
      water: [WATER_VS, WATER_FS],
      mask: [MASK_VS, MASK_FS],
      blur: [BG_VS, BLUR_FS],
      blit: [BG_VS, BLIT_FS]
    })
    this.blit = p.blit
    this.finish = finish
    this.water = p.water
    this.mask = p.mask
    this.blur = p.blur
    this.fill = p.fill
    this.line = p.line
    this.dot = p.dot
    this.stalk = p.stalk
    this.bg = p.bg
    gl.enable(gl.BLEND)
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)
  }

  setColors(colors: ReadonlyArray<string>) {
    colors.forEach((c, i) => this.colors.set(rgb(c), i * 3))
  }

  setHeight(data: Uint8Array, grid: { minX: number; minY: number; cell: number; w: number; h: number; max: number }) {
    const gl = this.gl
    this.height = grid
    this.heightTex = gl.createTexture()
    gl.bindTexture(gl.TEXTURE_2D, this.heightTex)
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1)
    // Red is the height; green and blue the height difference across the two neighbouring cells in x and y.
    const rgba = new Uint8Array(grid.w * grid.h * 4)
    const at = (x: number, y: number) => data[Math.min(grid.h - 1, Math.max(0, y)) * grid.w + Math.min(grid.w - 1, Math.max(0, x))]!
    for (let y = 0; y < grid.h; y++) {
      for (let x = 0; x < grid.w; x++) {
        const o = (y * grid.w + x) * 4
        rgba[o] = at(x, y)
        rgba[o + 1] = Math.round((at(x + 1, y) - at(x - 1, y)) / 2 + 127.5)
        rgba[o + 2] = Math.round((at(x, y + 1) - at(x, y - 1)) / 2 + 127.5)
        rgba[o + 3] = 255
      }
    }
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, grid.w, grid.h, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  }

  /** Glyph masks, white on transparent, in a square grid of cells. Called again when the theme changes (its stroke). */
  setGlyphs(atlas: HTMLCanvasElement, cols: number) {
    const gl = this.gl
    this.glyphCols = cols
    if (this.glyphTex) gl.deleteTexture(this.glyphTex)
    this.glyphTex = gl.createTexture()
    gl.bindTexture(gl.TEXTURE_2D, this.glyphTex)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, atlas)
    gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
  }

  /**
   * The shore field: the land mask in a box (metres), blurred twice on the
   * GPU, red narrow and green wide. Made once, when the first pack arrives;
   * call after ready().
   */
  buildShore(land: Mesh, box: { minX: number; minY: number; maxX: number; maxY: number }) {
    const gl = this.gl
    const size = 512
    this.shoreBox = [box.minX, box.minY, 1 / (box.maxX - box.minX), 1 / (box.maxY - box.minY)]
    const target = () => {
      const tex = gl.createTexture()!
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      const fbo = gl.createFramebuffer()!
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
      return { tex, fbo }
    }
    const [a, b, c] = [target(), target(), target()]
    gl.viewport(0, 0, size, size)
    gl.disable(gl.BLEND)
    gl.bindFramebuffer(gl.FRAMEBUFFER, a.fbo)
    gl.clearColor(0, 0, 0, 1)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.useProgram(this.mask.program)
    gl.uniform1f(this.mask.u.u_q!, this.quant)
    gl.uniform4fv(this.mask.u.u_sbox!, this.shoreBox)
    gl.bindVertexArray(land.vao)
    gl.drawElements(gl.TRIANGLES, land.count, land.type, 0)
    gl.bindVertexArray(null)
    gl.useProgram(this.blur.program)
    gl.activeTexture(gl.TEXTURE2)
    gl.uniform1i(this.blur.u.u_src!, 2)
    for (const [src, dst, dir, second] of [[a, b, [1 / size, 0], 0], [b, c, [0, 1 / size], 1]] as const) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, dst.fbo)
      gl.bindTexture(gl.TEXTURE_2D, src.tex)
      gl.uniform2f(this.blur.u.u_dir!, dir[0], dir[1])
      gl.uniform1f(this.blur.u.u_second!, second)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.enable(gl.BLEND)
    for (const t of [a, b, c]) gl.deleteFramebuffer(t.fbo)
    gl.deleteTexture(a.tex)
    gl.deleteTexture(b.tex)
    this.shoreTex = c.tex
  }

  get hasShore() {
    return this.shoreTex !== null
  }

  mesh(pos: Int16Array, index: Uint16Array | Uint32Array): Mesh {
    const gl = this.gl
    const vao = gl.createVertexArray()!
    gl.bindVertexArray(vao)
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ARRAY_BUFFER, pos, gl.STATIC_DRAW)
    gl.enableVertexAttribArray(this.fill.a.a_pos!)
    gl.vertexAttribPointer(this.fill.a.a_pos!, 2, gl.SHORT, false, 4, 0)
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, index, gl.STATIC_DRAW)
    gl.bindVertexArray(null)
    return { vao, type: index instanceof Uint32Array ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT, count: index.length }
  }

  lines(pos: Int16Array): Lines {
    const gl = this.gl
    const buffer = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
    gl.bufferData(gl.ARRAY_BUFFER, segments(pos), gl.STATIC_DRAW)
    const vao = gl.createVertexArray()!
    gl.bindVertexArray(vao)
    gl.enableVertexAttribArray(this.line.a.a_a!)
    gl.enableVertexAttribArray(this.line.a.a_b!)
    gl.vertexAttribPointer(this.line.a.a_a!, 3, gl.SHORT, false, 16, 0)
    gl.vertexAttribPointer(this.line.a.a_b!, 3, gl.SHORT, false, 16, 8)
    gl.bindVertexArray(null)
    return { buffer, vao }
  }

  /** Rewrites a dynamic line stream (the route). */
  updateLines(lines: Lines, pos: Int16Array) {
    const gl = this.gl
    gl.bindBuffer(gl.ARRAY_BUFFER, lines.buffer)
    gl.bufferData(gl.ARRAY_BUFFER, segments(pos), gl.DYNAMIC_DRAW)
  }

  places(pos: Int16Array, attr: Uint16Array, state: Uint8Array): PlaceSet {
    const gl = this.gl
    const posBuf = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, posBuf)
    gl.bufferData(gl.ARRAY_BUFFER, six(pad4(pos), 4), gl.STATIC_DRAW)
    const attrBuf = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, attrBuf)
    gl.bufferData(gl.ARRAY_BUFFER, six(attr, 2), gl.STATIC_DRAW)
    const stateBuf = gl.createBuffer()!
    gl.bindBuffer(gl.ARRAY_BUFFER, stateBuf)
    gl.bufferData(gl.ARRAY_BUFFER, six(state, 4), gl.DYNAMIC_DRAW)
    const vaoFor = (p: Program, withState: boolean) => {
      const vao = gl.createVertexArray()!
      gl.bindVertexArray(vao)
      gl.bindBuffer(gl.ARRAY_BUFFER, posBuf)
      gl.enableVertexAttribArray(p.a.a_pos!)
      gl.vertexAttribPointer(p.a.a_pos!, 3, gl.SHORT, false, 8, 0)
      gl.bindBuffer(gl.ARRAY_BUFFER, attrBuf)
      gl.enableVertexAttribArray(p.a.a_attr!)
      gl.vertexAttribIPointer(p.a.a_attr!, 2, gl.UNSIGNED_SHORT, 4, 0)
      if (withState) {
        gl.bindBuffer(gl.ARRAY_BUFFER, stateBuf)
        gl.enableVertexAttribArray(p.a.a_state!)
        gl.vertexAttribIPointer(p.a.a_state!, 2, gl.UNSIGNED_BYTE, 4, 0)
      }
      gl.bindVertexArray(null)
      return vao
    }
    return { dots: vaoFor(this.dot, true), stalks: vaoFor(this.stalk, false), pos: posBuf, attr: attrBuf, state: stateBuf, count: pos.length / 3 }
  }

  updateState(set: PlaceSet, state: Uint8Array) {
    const gl = this.gl
    gl.bindBuffer(gl.ARRAY_BUFFER, set.state)
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, six(state, 4))
  }

  resize(width: number, height: number, dpr: number) {
    const w = Math.max(1, Math.round(width * dpr))
    const h = Math.max(1, Math.round(height * dpr))
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w
      this.canvas.height = h
    }
    this.vw = w
    this.vh = h
  }

  /**
   * Draws the next frame at `scale` of the canvas's resolution, into an
   * offscreen target that `end` scales up: cheaper fill while moving, with
   * no canvas reallocation. 1 draws straight to the canvas.
   */
  target(scale: number) {
    const gl = this.gl
    this.lowOn = scale < 1
    if (!this.lowOn) {
      this.vw = this.canvas.width
      this.vh = this.canvas.height
      return
    }
    const w = Math.max(1, Math.round(this.canvas.width * scale))
    const h = Math.max(1, Math.round(this.canvas.height * scale))
    if (!this.low || this.low.w !== w || this.low.h !== h) {
      if (this.low) {
        gl.deleteFramebuffer(this.low.fbo)
        gl.deleteTexture(this.low.tex)
      }
      const tex = gl.createTexture()!
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      const fbo = gl.createFramebuffer()!
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
      this.low = { fbo, tex, w, h }
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.low.fbo)
    this.vw = w
    this.vh = h
  }

  /** Finishes a frame: a reduced one is scaled up onto the canvas. */
  end() {
    if (!this.lowOn || !this.low) return
    const gl = this.gl
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, this.canvas.width, this.canvas.height)
    gl.disable(gl.BLEND)
    gl.useProgram(this.blit.program)
    gl.activeTexture(gl.TEXTURE2)
    gl.bindTexture(gl.TEXTURE_2D, this.low.tex)
    gl.uniform1i(this.blit.u.u_src!, 2)
    gl.bindVertexArray(null)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    gl.enable(gl.BLEND)
  }

  private terrain(p: Program, f: Frame) {
    const gl = this.gl
    const g = this.height
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, this.heightTex)
    gl.uniform1i(p.u.u_height!, 0)
    gl.uniform4f(p.u.u_hgrid!, g.minX, g.minY, 1 / (g.w * g.cell), 1 / (g.h * g.cell))
    gl.uniform1f(p.u.u_hmax!, g.max)
    gl.uniform1f(p.u.u_zs!, this.zs(f))
  }

  /** Height exaggeration: none from straight above, growing with the tilt, less when close. */
  zs(f: Frame) {
    const metresToCamera = f.camera.distance / f.camera.scale
    return f.tilt * Math.min(2.5, (0.3 * metresToCamera) / Math.max(1, this.height.max))
  }

  private fog(p: Program, f: Frame, fog: [number, number, number]) {
    const gl = this.gl
    const d = f.camera.distance
    gl.uniform3f(p.u.u_fogColor!, ...fog)
    gl.uniform2f(p.u.u_fog!, f.tilt > 0.01 ? d * 1.3 : 1e9, f.tilt > 0.01 ? d * 4.2 : 2e9)
  }

  begin(f: Frame, style: Style) {
    const gl = this.gl
    gl.viewport(0, 0, this.vw, this.vh)
    const water = rgb(style.water)
    gl.useProgram(this.bg.program)
    gl.uniform3f(this.bg.u.u_color!, ...water)
    gl.uniform3f(this.bg.u.u_horizon!, ...rgb(style.horizon))
    gl.uniform1f(this.bg.u.u_tilt!, f.tilt)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
    if (!this.shoreTex) return
    const p = this.water
    gl.useProgram(p.program)
    gl.uniformMatrix4fv(p.u.u_vp!, false, f.camera.matrix)
    // The sea reaches well past the field; past the far plane the background carries on in the fog's colour.
    const [x0, y0, iw, ih] = this.shoreBox as [number, number, number, number]
    const m = 60_000
    gl.uniform4f(p.u.u_extent!, x0 - m, y0 - m, x0 + 1 / iw + m, y0 + 1 / ih + m)
    gl.uniform4fv(p.u.u_sbox!, this.shoreBox)
    gl.uniform3f(p.u.u_color!, ...water)
    gl.uniform3f(p.u.u_shallows!, ...rgb(style.shallows))
    gl.uniform3f(p.u.u_shoreline!, ...rgb(style.shoreline))
    gl.uniform1f(p.u.u_shoreStrength!, style.shorelineStrength)
    gl.uniform2f(p.u.u_vs!, this.vw, this.vh)
    gl.activeTexture(gl.TEXTURE2)
    gl.bindTexture(gl.TEXTURE_2D, this.shoreTex)
    gl.uniform1i(p.u.u_shore!, 2)
    this.fog(p, f, rgb(style.fog))
    gl.bindVertexArray(null)
    gl.drawArrays(gl.TRIANGLES, 0, 6)
  }

  drawMesh(mesh: Mesh, color: string, f: Frame, style: Style, first = 0, count = mesh.count, alpha = 1) {
    if (!count || alpha <= 0) return
    const gl = this.gl
    const p = this.fill
    gl.useProgram(p.program)
    gl.uniformMatrix4fv(p.u.u_vp!, false, f.camera.matrix)
    gl.uniform1f(p.u.u_q!, this.quant)
    gl.uniform3f(p.u.u_color!, ...rgb(color))
    gl.uniform1f(p.u.u_relief!, 1.6 + 2.5 * f.tilt)
    gl.uniform1f(p.u.u_alpha!, alpha)
    gl.uniform2f(p.u.u_shade!, style.shading.ambient, style.shading.diffuse)
    this.terrain(p, f)
    this.fog(p, f, rgb(style.fog))
    gl.bindVertexArray(mesh.vao)
    gl.drawElements(gl.TRIANGLES, count, mesh.type, first * (mesh.type === gl.UNSIGNED_INT ? 4 : 2))
  }

  /** Draws vertices [first, first + count) of a stream as segments. */
  drawLines(lines: Lines, ranges: ReadonlyArray<readonly [number, number]>, color: string, alpha: number, width: number, f: Frame, style: Style, dash = 0, lift = 0) {
    if (!ranges.length || alpha <= 0 || width <= 0) return
    const gl = this.gl
    const p = this.line
    gl.useProgram(p.program)
    gl.uniformMatrix4fv(p.u.u_vp!, false, f.camera.matrix)
    gl.uniform2f(p.u.u_vs!, this.vw, this.vh)
    gl.uniform1f(p.u.u_w!, width * f.dpr)
    gl.uniform1f(p.u.u_q!, this.quant)
    gl.uniform1f(p.u.u_zs!, this.zs(f))
    gl.uniform1f(p.u.u_zlift!, lift)
    gl.uniform1f(p.u.u_dash!, dash * f.dpr)
    const [r, g, b] = rgb(color)
    gl.uniform4f(p.u.u_color!, r * alpha, g * alpha, b * alpha, alpha)
    this.fog(p, f, rgb(style.fog))
    gl.bindVertexArray(lines.vao)
    gl.bindBuffer(gl.ARRAY_BUFFER, lines.buffer)
    for (const [first, count] of ranges) {
      if (count < 2) continue
      gl.drawArrays(gl.TRIANGLES, first * 6, (count - 1) * 6)
    }
  }

  drawStalks(set: PlaceSet, f: Frame, ranges: Ranges) {
    if (f.tilt < 0.05 || !ranges.length) return
    const gl = this.gl
    const p = this.stalk
    gl.useProgram(p.program)
    gl.uniformMatrix4fv(p.u.u_vp!, false, f.camera.matrix)
    gl.uniform2f(p.u.u_vs!, this.vw, this.vh)
    gl.uniform1f(p.u.u_dpr!, f.dpr)
    gl.uniform1f(p.u.u_q!, this.quant)
    gl.uniform1f(p.u.u_zoom!, f.camera.zoom)
    gl.uniform1ui(p.u.u_mask!, f.mask >>> 0)
    gl.uniform1ui(p.u.u_early!, f.early >>> 0)
    gl.uniform3fv(p.u.u_colors!, this.colors)
    gl.uniform1f(p.u.u_alpha!, Math.min(1, f.tilt * 2) * f.dim)
    this.terrain(p, f)
    gl.bindVertexArray(set.stalks)
    this.instances(set, p, ranges, false)
  }

  drawPlaces(set: PlaceSet, f: Frame, ranges: Ranges, style: Style) {
    if (!ranges.length) return
    const gl = this.gl
    const p = this.dot
    gl.useProgram(p.program)
    gl.uniformMatrix4fv(p.u.u_vp!, false, f.camera.matrix)
    gl.uniform2f(p.u.u_vs!, this.vw, this.vh)
    gl.uniform1f(p.u.u_dpr!, f.dpr)
    gl.uniform1f(p.u.u_q!, this.quant)
    gl.uniform1f(p.u.u_zoom!, f.camera.zoom)
    gl.uniform1ui(p.u.u_mask!, f.mask >>> 0)
    gl.uniform1ui(p.u.u_early!, f.early >>> 0)
    gl.uniform3fv(p.u.u_colors!, this.colors)
    gl.uniform1f(p.u.u_dim!, f.dim)
    gl.uniform1f(p.u.u_glyphCols!, this.glyphCols)
    gl.uniform1f(p.u.u_dist!, f.camera.distance)
    gl.uniform3f(p.u.u_plate!, ...rgb(style.places.plate))
    gl.uniform3f(p.u.u_edge!, ...rgb(style.places.edge))
    gl.activeTexture(gl.TEXTURE1)
    gl.bindTexture(gl.TEXTURE_2D, this.glyphTex)
    gl.uniform1i(p.u.u_glyphs!, 1)
    this.terrain(p, f)
    gl.bindVertexArray(set.dots)
    this.instances(set, p, ranges, true)
  }

  /** Quads over runs of places. */
  private instances(set: PlaceSet, _p: Program, ranges: Ranges, _withState: boolean) {
    const gl = this.gl
    for (const [first, count] of ranges) gl.drawArrays(gl.TRIANGLES, first * 6, count * 6)
  }
}
