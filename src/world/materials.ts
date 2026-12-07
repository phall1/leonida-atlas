/**
 * The world's materials in TSL: terrain and water, the open ocean, buildings,
 * roads, vegetation and the sky. One material per kind, shared by every tile,
 * so each shader compiles once. Everything is procedural.
 */
import { BackSide, DoubleSide } from "three"
import {
  abs,
  attribute,
  cameraPosition,
  clamp,
  cos,
  dot,
  exp,
  float,
  floor,
  Fn,
  fract,
  fwidth,
  length,
  max,
  mix,
  mx_noise_float,
  normalize,
  normalWorld,
  positionLocal,
  positionWorld,
  pow,
  reflect,
  select,
  sin,
  smoothstep,
  step,
  vec2,
  vec3
} from "three/tsl"
import { MeshBasicNodeMaterial } from "three/webgpu"
import { fresnel, hash2, haze, lit, Sky, skyColor, viewDir } from "./shading.ts"

// TSL node graphs are typed loosely: three's TSL types do not compose through `Fn` parameters.
// eslint-disable-next-line typescript/no-explicit-any
type N = any

const rgb = (r: number, g: number, b: number) => vec3(r, g, b)

/** Sum of four travelling waves and their slope: the sea's normal at `p` (world xz). */
const waveNormal = Fn(([p, strength]: [N, N]) => {
  const t = Sky.time
  let dx: N = float(0)
  let dz: N = float(0)
  const waves: ReadonlyArray<readonly [number, number, number, number]> = [
    [0.021, 0.013, 0.35, 0.9],
    [-0.017, 0.029, 0.22, 1.25],
    [0.061, -0.043, 0.07, 2.1],
    [-0.093, -0.071, 0.035, 2.9]
  ]
  for (const [kx, kz, a, w] of waves) {
    const phase = p.x.mul(kx).add(p.y.mul(kz)).add(t.mul(w))
    const c = cos(phase).mul(a)
    dx = dx.add(c.mul(kx))
    dz = dz.add(c.mul(kz))
  }
  const chop = mx_noise_float(vec3(p.x.mul(0.35), t.mul(0.6), p.y.mul(0.35))).mul(0.045)
  return normalize(vec3(dx.add(chop).negate().mul(strength), 1, dz.add(chop.mul(0.7)).negate().mul(strength)))
})

/**
 * Water at world point `p` with `depth` metres below it and `shore` the signed
 * distance to land (negative offshore): depth colour, sky reflection, the
 * sun's glitter, and foam where it meets the land.
 */
export const water = Fn(([p, depth, shore]: [N, N, N]) => {
  const v = viewDir()
  const distance = length(cameraPosition.sub(p))
  // Waves fade with distance so far water stays calm rather than sparkling noise.
  const strength = float(1).div(distance.mul(0.0006).add(1))
  const n = waveNormal(vec2(p.x, p.z), strength)
  const shallow = rgb(0.05, 0.36, 0.34)
  const deep = rgb(0.003, 0.03, 0.065)
  const murk = float(1).sub(exp(depth.mul(-0.16)))
  const body = mix(shallow, deep, murk)
  const sunUp = smoothstep(-0.1, 0.05, Sky.sunDir.y)
  const bodyLit = body.mul(Sky.ambient.mul(0.9).add(Sky.light.mul(max(Sky.lightDir.y, 0).mul(0.22))))
  const r = reflect(v.negate(), n)
  const reflected = skyColor(normalize(vec3(r.x, abs(r.y), r.z)))
  const f = fresnel(n, v, float(0.02))
  const half = normalize(Sky.lightDir.add(v))
  const glitter = pow(max(dot(n, half), 0), 380).mul(60).add(pow(max(dot(n, half), 0), 60).mul(0.6))
  const spec = Sky.light.mul(glitter).mul(mix(float(0.25), float(1), sunUp))
  // Foam: bands lapping at the shore, broken up by noise.
  const lap = sin(shore.mul(0.9).add(Sky.time.mul(1.6))).mul(0.5).add(0.5)
  const broken = mx_noise_float(vec3(p.x.mul(0.18), Sky.time.mul(0.3), p.z.mul(0.18))).mul(0.5).add(0.5)
  const foam = smoothstep(-9, -0.5, shore).mul(smoothstep(0.35, 0.85, lap.mul(broken).add(smoothstep(-2.5, 0, shore))))
  const foamLit = Sky.ambient.add(Sky.light.mul(max(Sky.lightDir.y, 0.05))).mul(0.75)
  const color = mix(bodyLit, reflected, f).add(spec)
  return mix(color, foamLit, foam.mul(0.85))
})

/** Terrain land: sand, scrub, forest, wetland, city ground and rock, lit by the sun, with lights at night. */
export const terrainMaterial = () => {
  const material = new MeshBasicNodeMaterial()
  const field = attribute("field", "vec4")
  const extra = attribute("extra", "vec2")
  material.colorNode = Fn(() => {
    const p = positionWorld
    const n = normalize(normalWorld)
    const distance = length(cameraPosition.sub(p))
    const detail = float(1).sub(smoothstep(3000, 12000, distance))
    const n1 = mx_noise_float(vec3(p.x.mul(0.004), 0, p.z.mul(0.004)))
    const n2 = mx_noise_float(vec3(p.x.mul(0.03), 1.7, p.z.mul(0.03)))
    const n3 = mx_noise_float(vec3(p.x.mul(0.21), 3.1, p.z.mul(0.21))).mul(detail)
    const grain = n1.mul(0.5).add(n2.mul(0.35)).add(n3.mul(0.15))
    // Coast with a little irregularity so the tile grid never shows.
    const land = field.x.add(n2.mul(3.5)).add(n3.mul(1.5))
    const sand = smoothstep(-3, 3, field.y.add(n2.mul(6)))
    const forest = smoothstep(-6, 6, field.z.add(n1.mul(14)))
    const urban = smoothstep(-8, 8, field.w)
    const wet = smoothstep(-10, 10, extra.x.add(n1.mul(12)))
    const shoreSand = smoothstep(16, 3, land).mul(float(1).sub(urban.mul(0.8)))
    // Albedos (linear).
    const scrub = mix(rgb(0.1, 0.12, 0.045), rgb(0.2, 0.19, 0.08), grain.mul(0.5).add(0.5))
    const canopy = mix(rgb(0.022, 0.06, 0.02), rgb(0.06, 0.11, 0.035), smoothstep(-0.4, 0.6, n3.add(n2.mul(0.6))))
    const marsh = mix(rgb(0.09, 0.1, 0.04), rgb(0.035, 0.05, 0.04), smoothstep(0.1, 0.5, n2.add(n1.mul(0.5))))
    const lawn = rgb(0.07, 0.12, 0.04)
    const paving = mix(rgb(0.17, 0.165, 0.155), rgb(0.27, 0.26, 0.24), smoothstep(-0.5, 0.6, n3))
    const city = mix(paving, lawn, smoothstep(0.35, 0.6, n2).mul(0.6))
    const beach = mix(rgb(0.62, 0.53, 0.38), rgb(0.42, 0.35, 0.25), smoothstep(5, 0, land))
    const rock = mix(rgb(0.2, 0.18, 0.15), rgb(0.33, 0.3, 0.26), grain.mul(0.5).add(0.5))
    let albedo: N = scrub
    albedo = mix(albedo, marsh, wet)
    albedo = mix(albedo, canopy, forest)
    albedo = mix(albedo, city, urban)
    albedo = mix(albedo, beach, max(sand, shoreSand))
    const steep = smoothstep(0.86, 0.7, n.y).mul(float(1).sub(urban))
    albedo = mix(albedo, rock, steep)
    // Forest canopies are lumpy: shade the crowns.
    const crowns = mix(float(1), smoothstep(-0.6, 0.5, n3).mul(0.5).add(0.6), forest.mul(detail))
    const ground = lit(albedo, n, crowns)
    // Night: the city's lights, a point every ~14 m that blurs into a glow from afar.
    const cell = vec2(p.x, p.z).div(14)
    const id = floor(cell)
    const h = hash2(id)
    const spot = vec2(hash2(id.add(17.3)), hash2(id.add(41.9))).mul(0.6).add(0.2)
    const d = length(fract(cell).sub(spot)).mul(14)
    const blur = clamp(fwidth(p.x).mul(0.35), 0.8, 14)
    const point = smoothstep(blur, 0, d).mul(step(0.45, h))
    const average = float(0.55 * 0.02)
    const near = float(1).sub(smoothstep(4, 14, blur))
    const sparkle = mix(average.mul(9), point, near)
    const warm = mix(rgb(1, 0.5, 0.16), rgb(0.85, 0.9, 1), step(0.85, h))
    const lights = warm.mul(sparkle).mul(urban).mul(Sky.night).mul(5)
    const landColor = ground.add(lights)
    // Water: the sea (heights below 0 give its depth) and lakes (depth from the shore).
    const depth = max(extra.y, land.negate().mul(0.08))
    const sea = water(p, depth, land)
    const isWater = smoothstep(0.6, -0.6, land)
    return haze(mix(landColor, sea, isWater), p)
  })()
  return material
}

/** The open ocean beyond the tiles: deep water to the horizon. */
export const oceanMaterial = () => {
  const material = new MeshBasicNodeMaterial()
  material.colorNode = Fn(() => haze(water(positionWorld, float(60), float(-1000)), positionWorld))()
  return material
}

/** The sky dome: gradient, sun disc, and stars at night. Drawn behind everything. */
export const skyMaterial = () => {
  const material = new MeshBasicNodeMaterial({ side: BackSide, depthWrite: false })
  material.colorNode = Fn(() => {
    const dir = normalize(positionWorld.sub(cameraPosition))
    const base = skyColor(dir)
    const toward = max(dot(dir, Sky.sunDir), 0)
    const disc = smoothstep(0.99955, 0.99975, toward).mul(smoothstep(-0.02, 0.01, dir.y))
    const sun = Sky.light.mul(disc).mul(6)
    // Stars: hashed cells on the sphere, fading in at night and toward the zenith.
    const cell = vec2(dir.x.div(dir.y.add(1.2)), dir.z.div(dir.y.add(1.2))).mul(380)
    const id = floor(cell)
    const h = hash2(id)
    const star = smoothstep(0.18, 0, length(fract(cell).sub(0.5))).mul(step(0.985, h)).mul(hash2(id.add(3.3)).mul(2).add(0.4))
    const stars = vec3(star).mul(Sky.night).mul(smoothstep(0.02, 0.3, dir.y))
    return base.add(sun).add(stars)
  })()
  return material
}

/**
 * Buildings: unit boxes (x, z in −0.5 … 0.5, y in 0 … 1) scaled per instance.
 * `building` is (width, depth, height, style + seed / 2) per instance.
 */
export const buildingMaterial = () => {
  const material = new MeshBasicNodeMaterial()
  const b = attribute("building", "vec4")
  material.colorNode = Fn(() => {
    const width = b.x
    const depth = b.y
    const height = b.z
    const style = floor(b.w)
    const seed = fract(b.w).mul(2)
    const local = positionLocal
    const n = normalize(normalWorld)
    const v = viewDir()
    const roof = step(0.5, n.y)
    // Facade coordinates in metres: along the face and up it.
    const onX = step(0.5, abs(attribute("normal", "vec3").x))
    const u = mix(local.x.mul(width), local.z.mul(depth), onX)
    const y = local.y.mul(height)
    const isDeco = step(-0.5, style).mul(step(style, 0.5))
    const isHouse = step(0.5, style).mul(step(style, 1.5))
    const isConcrete = step(1.5, style).mul(step(style, 2.5))
    const isGlass = step(2.5, style).mul(step(style, 3.5))
    const isCondo = step(3.5, style).mul(step(style, 4.5))
    const isShed = step(4.5, style)
    const floorHeight = mix(float(3.6), float(4.1), isGlass).mul(mix(float(1), float(1.25), isShed))
    const bay = mix(float(3.2), float(1.9), isGlass)
    const fu = fract(u.div(bay))
    const fv = fract(y.div(floorHeight))
    const floorId = floor(y.div(floorHeight))
    const bayId = floor(u.div(bay))
    // Window openings: wide glazing on towers, punched windows on stucco.
    const ww = mix(float(0.34), float(0.44), isGlass.add(isCondo).min(1))
    const sharp = smoothstep(ww.add(0.04), ww, abs(fu.sub(0.5))).mul(smoothstep(0.24, 0.3, fv)).mul(smoothstep(0.9, 0.84, fv))
    // Where a pixel covers most of a window bay, draw the average instead of aliasing into moiré.
    const footprint = max(fwidth(u).div(bay), fwidth(y).div(floorHeight))
    const window = mix(sharp, ww.mul(2).mul(0.6), smoothstep(0.25, 0.7, footprint))
    const groundFloor = step(y, 0.4)
    const hasWindows = float(1).sub(isShed).mul(float(1).sub(roof)).mul(float(1).sub(groundFloor))
    const glazing = window.mul(hasWindows)
    // Wall colours by style; deco picks a pastel from the seed.
    const pastel = mix(
      mix(rgb(0.85, 0.42, 0.52), rgb(0.42, 0.78, 0.66), step(0.33, seed)),
      mix(rgb(0.95, 0.66, 0.45), rgb(0.62, 0.58, 0.86), step(0.5, fract(seed.mul(7.3)))),
      step(0.66, seed)
    )
    const pastelSoft = mix(pastel, rgb(0.92, 0.88, 0.78), step(0.8, fract(seed.mul(3.7))).mul(0.8))
    let wall: N = rgb(0.5, 0.5, 0.48)
    wall = mix(wall, pastelSoft, isDeco)
    wall = mix(wall, mix(rgb(0.82, 0.79, 0.72), rgb(0.9, 0.86, 0.74), seed), isHouse)
    wall = mix(wall, mix(rgb(0.42, 0.42, 0.4), rgb(0.6, 0.58, 0.54), seed), isConcrete)
    wall = mix(wall, mix(rgb(0.16, 0.2, 0.22), rgb(0.3, 0.32, 0.34), seed), isGlass)
    wall = mix(wall, rgb(0.86, 0.86, 0.84), isCondo)
    wall = mix(wall, mix(rgb(0.4, 0.4, 0.37), rgb(0.55, 0.5, 0.44), seed), isShed)
    // Condo balconies: white slab edges every floor.
    const slab = smoothstep(0.08, 0.02, fv).mul(isCondo.add(isGlass.mul(0.5)))
    wall = mix(wall, rgb(0.9, 0.9, 0.88), slab)
    const roofColor = mix(
      mix(rgb(0.34, 0.33, 0.31), rgb(0.5, 0.49, 0.47), seed),
      mix(rgb(0.42, 0.15, 0.07), rgb(0.55, 0.24, 0.12), seed),
      isHouse
    )
    const albedo = mix(wall, roofColor, roof)
    // Contact shadow at the foot, darker corners.
    const ao = mix(float(0.55), float(1), smoothstep(0, 7, y)).mul(mix(float(1), float(0.85), roof.mul(0)))
    const wallLit = lit(albedo, n, float(1)).mul(ao)
    // Glass: the sky in reflection, a dark interior behind it.
    const f = fresnel(n, v, float(0.06))
    const r = reflect(v.negate(), n)
    const sky = skyColor(normalize(vec3(r.x, max(r.y, -0.2), r.z)))
    const glassTint = mix(rgb(0.02, 0.035, 0.045), rgb(0.03, 0.07, 0.08), isGlass)
    const half = normalize(Sky.lightDir.add(v))
    const glint = Sky.light.mul(pow(max(dot(n, half), 0), 220).mul(3))
    const glass = mix(glassTint.mul(Sky.ambient.add(0.15)), sky, f.mul(1.3).min(1)).add(glint)
    // Night: some windows lit, warm or cool, more in the evening.
    const roll = hash2(vec2(floorId.add(seed.mul(97)), bayId.add(seed.mul(331))))
    const share = mix(float(0.22), float(0.34), isGlass.add(isCondo).min(1))
    const on = mix(step(float(1).sub(share), roll), share.mul(0.55), smoothstep(0.25, 0.7, footprint)).mul(Sky.night)
    const lamp = mix(rgb(1, 0.62, 0.3), rgb(0.75, 0.85, 1), step(0.7, hash2(vec2(roll, seed))))
    const lit2 = lamp.mul(on).mul(hash2(vec2(bayId, floorId)).mul(1.1).add(0.7))
    const glassColor = glass.add(lit2)
    // Tower crowns glow at night: the Vice City skyline's neon tops.
    const tall = step(55, height).mul(isGlass.add(isCondo).min(1))
    const crownBand = smoothstep(height.sub(5), height.sub(3.5), y).mul(smoothstep(height, height.sub(0.6), y)).mul(float(1).sub(roof))
    const neon = mix(mix(rgb(1, 0.1, 0.55), rgb(0.1, 0.85, 1), step(0.4, seed)), rgb(0.6, 0.25, 1), step(0.75, seed))
    const crown = neon.mul(crownBand).mul(tall).mul(Sky.night).mul(7)
    // Street level glows at night: shopfronts.
    const shops = rgb(1, 0.7, 0.4).mul(smoothstep(4.2, 1.2, y).mul(smoothstep(0.2, 1, y))).mul(float(1).sub(roof)).mul(float(1).sub(isHouse)).mul(Sky.night).mul(0.8)
    const color = mix(wallLit, glassColor, glazing).add(crown).add(shops)
    return haze(color, positionWorld)
  })()
  return material
}

/**
 * Roads. `road` is (along metres, across −1 … 1, kind, half width): kind 0
 * highway, 1 street, 2 track, 3 deck side, 4 pillar.
 */
export const roadMaterial = () => {
  const material = new MeshBasicNodeMaterial({ polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -4 })
  const road = attribute("road", "vec4")
  material.colorNode = Fn(() => {
    const p = positionWorld
    const n = normalize(normalWorld)
    const along = road.x
    const across = road.y
    const kind = road.z
    const half = road.w
    const isHighway = step(kind, 0.5)
    const isStreet = step(0.5, kind).mul(step(kind, 1.5))
    const isTrack = step(1.5, kind).mul(step(kind, 2.5))
    const isStructure = step(2.5, kind)
    const metres = across.mul(half)
    const distance = length(cameraPosition.sub(p))
    const grit = mx_noise_float(vec3(p.x.mul(0.5), 0, p.z.mul(0.5))).mul(0.012)
    const asphalt = mix(rgb(0.055, 0.056, 0.06), rgb(0.1, 0.1, 0.097), isHighway).add(grit)
    const dirt = rgb(0.2, 0.15, 0.09)
    const concrete = rgb(0.34, 0.33, 0.31)
    let albedo: N = mix(asphalt, dirt, isTrack)
    // Markings, faded out where a pixel spans more than they are wide.
    const px = fwidth(metres).add(0.001)
    const line = Fn(([offset, widthM]: [N, N]) => smoothstep(widthM.add(px), widthM, abs(metres.sub(offset))).mul(smoothstep(0.6, 0.12, px)))
    const dash = step(fract(along.div(9)), 0.4)
    const edge = half.sub(0.6)
    const highwayLines = line(edge, float(0.1))
      .add(line(edge.negate(), float(0.1)))
      .add(line(half.mul(0.5), float(0.07)).mul(dash))
      .add(line(half.mul(-0.5), float(0.07)).mul(dash))
    const centre = line(float(0.18), float(0.06)).add(line(float(-0.18), float(0.06)))
    const yellow = rgb(0.6, 0.42, 0.06)
    const white = rgb(0.6, 0.6, 0.58)
    albedo = mix(albedo, white, highwayLines.mul(isHighway).min(1))
    albedo = mix(albedo, yellow, centre.mul(isHighway.add(isStreet)).min(1))
    albedo = mix(albedo, white, line(edge, float(0.06)).add(line(edge.negate(), float(0.06))).mul(isStreet).mul(0.6).min(1))
    albedo = mix(albedo, concrete, isStructure)
    const surface = lit(albedo, n, float(1))
    // Traffic: cars as small moving blocks of paint by day, head and tail lights by night.
    const lane = select(metres.greaterThan(0), float(1), float(-1))
    const laneCentre = abs(abs(metres).sub(half.mul(0.5)))
    const speed = mix(float(12), float(26), isHighway)
    const flow = along.mul(lane).sub(Sky.time.mul(speed))
    const slot = floor(flow.div(23))
    const car = step(fract(flow.div(23)), 0.2).mul(step(0.45, hash2(vec2(slot, lane.add(kind.mul(3)))))).mul(smoothstep(1.4, 0.9, laneCentre))
    const roadOnly = float(1).sub(isStructure).mul(float(1).sub(isTrack))
    const paint = mix(rgb(0.5, 0.05, 0.05), rgb(0.7, 0.7, 0.72), hash2(vec2(slot, 7)))
    const dayCars = mix(surface, lit(paint, n, float(1)), car.mul(roadOnly).mul(float(1).sub(Sky.night)).mul(smoothstep(900, 300, distance)))
    const beams = mix(rgb(4, 0.25, 0.12), rgb(3.5, 3.2, 2.6), step(0, lane)).mul(car).mul(roadOnly).mul(Sky.night)
    // Sodium street lights: pools every 32 m, a warm line from afar.
    const pool = exp(fract(along.div(32)).sub(0.5).mul(32).pow(2).div(-60)).mul(float(1).sub(abs(across).mul(0.3)))
    const far = smoothstep(300, 2500, distance)
    const sodium = rgb(1, 0.48, 0.14).mul(mix(pool.mul(0.75), float(0.16), far)).mul(Sky.night).mul(roadOnly).mul(mix(float(0.6), float(1.1), isHighway))
    return haze(dayCars.add(beams).add(sodium), p)
  })()
  return material
}

/** Trees and palms: vertex-coloured, swaying a little in the wind. */
export const vegetationMaterial = () => {
  const material = new MeshBasicNodeMaterial({ side: DoubleSide })
  const color = attribute("color", "vec3")
  const sway = attribute("sway", "float")
  material.positionNode = Fn(() => {
    const p = positionLocal
    const phase = Sky.time.mul(1.3).add(positionWorld.x.mul(0.05)).add(positionWorld.z.mul(0.07))
    return p.add(vec3(sin(phase).mul(sway).mul(0.35), 0, cos(phase.mul(0.8)).mul(sway).mul(0.25)))
  })()
  material.colorNode = Fn(() => {
    const n = normalize(normalWorld)
    const v = viewDir()
    const through = pow(max(dot(v.negate(), Sky.lightDir), 0), 4).mul(0.35)
    const albedo = color
    const shade = lit(albedo, n, float(1)).add(albedo.mul(Sky.light).mul(through))
    return haze(shade, positionWorld)
  })()
  return material
}

/** Point-of-interest pins: a glowing diamond in the layer's colour. */
export const pinMaterial = () => {
  const material = new MeshBasicNodeMaterial({ transparent: true, depthWrite: false })
  const color = attribute("color", "vec3")
  material.colorNode = Fn(() => {
    const n = normalize(normalWorld)
    const v = viewDir()
    const rim = float(1).sub(max(dot(n, v), 0))
    return color.mul(rim.mul(1.6).add(0.9)).mul(mix(float(1.2), float(2.2), Sky.night))
  })()
  material.opacityNode = float(0.92)
  return material
}
