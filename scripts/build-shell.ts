/**
 * Writes `src/web/shell.svg`: a small, coarse drawing of the island (land,
 * towns, greenery, highways) from our own traced basemap. Vite inlines it in
 * the page, so the map is on screen before any script runs; the interactive
 * map then draws over it at exactly the same place.
 *
 *   bun scripts/build-shell.ts
 */
import { type Pt, signedArea, simplifyLine, simplifyRing } from "./basemap/geometry.ts"
import { SHELL_BOUNDS, SHELL_COLORS } from "../src/web/shell.ts"

type Geometry = { readonly type: string; readonly coordinates: any }
type Collection = { readonly features: ReadonlyArray<{ readonly properties: Record<string, unknown>; readonly geometry: Geometry }> }

const root = new URL("../", import.meta.url).pathname
const METRES_PER_DEGREE = 111_319.490_793
const read = async (file: string) => (await Bun.file(`${root}public/basemap/${file}`).json()) as Collection

/** Degrees to SVG units: game metres / 10 from the top-left of the bounds, y down. */
const UNIT = 10
const toSvg = ([lng, lat]: ReadonlyArray<number>): Pt => [
  Math.round((lng! * METRES_PER_DEGREE - SHELL_BOUNDS.minX) / UNIT),
  Math.round((SHELL_BOUNDS.maxY - lat! * METRES_PER_DEGREE) / UNIT)
]

const pathOf = (pts: ReadonlyArray<Pt>, close: boolean) => {
  let d = ""
  let prev: Pt | undefined
  for (const p of pts) {
    if (!prev) d += `M${p[0]} ${p[1]}`
    else {
      const dx = p[0] - prev[0]
      const dy = p[1] - prev[1]
      if (dx === 0 && dy === 0) continue
      d += `l${dx} ${dy}`
    }
    prev = p
  }
  return close ? `${d}z` : d
}

const polygons = (c: Collection, keep: (props: Record<string, unknown>) => boolean, tolerance: number, minArea: number) => {
  let d = ""
  for (const f of c.features) {
    if (!keep(f.properties)) continue
    const polys: Array<Array<Array<number[]>>> = f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.type === "MultiPolygon" ? f.geometry.coordinates : []
    for (const poly of polys) {
      for (const [i, ring] of poly.entries()) {
        const pts = simplifyRing(ring.map(toSvg), tolerance)
        if (pts.length < 4 || Math.abs(signedArea(pts)) < (i === 0 ? minArea : minArea * 2)) continue
        d += pathOf(pts, true)
      }
    }
  }
  return d
}

const land = await read("land.geojson")
const cover = await read("landcover.geojson")
const roads = await read("roads.geojson")

const landD = polygons(land, () => true, 2.5, 100)
const urbanD = polygons(cover, (p) => p.kind === "urban", 2.5, 150)
const greenD = polygons(cover, (p) => p.kind === "vegetation" || p.kind === "wetland", 3, 300)
/** Joins road pieces that meet end to end into long polylines, then simplifies them. */
const chain = (lines: ReadonlyArray<ReadonlyArray<Pt>>): Array<Array<Pt>> => {
  const key = (p: Pt) => `${p[0]},${p[1]}`
  const byEnd = new Map<string, Array<number>>()
  const add = (k: string, i: number) => byEnd.set(k, [...(byEnd.get(k) ?? []), i])
  lines.forEach((l, i) => (add(key(l[0]!), i), add(key(l.at(-1)!), i)))
  const used = new Set<number>()
  const take = (k: string) => (byEnd.get(k) ?? []).find((i) => !used.has(i))
  const out: Array<Array<Pt>> = []
  for (let i = 0; i < lines.length; i++) {
    if (used.has(i)) continue
    used.add(i)
    let line = [...lines[i]!]
    for (const forward of [true, false]) {
      for (;;) {
        const end = forward ? line.at(-1)! : line[0]!
        const next = take(key(end))
        if (next === undefined) break
        used.add(next)
        const pts = key(lines[next]![0]!) === key(end) ? [...lines[next]!] : [...lines[next]!].reverse()
        line = forward ? [...line, ...pts.slice(1)] : [...pts.reverse().slice(0, -1).reverse(), ...line]
      }
    }
    out.push(line)
  }
  return out
}

// Highways only, snapped to a 30 m grid: the shell is seen for a second at island scale.
const snap = ([x, y]: Pt): Pt => [Math.round(x / 3) * 3, Math.round(y / 3) * 3]
const majors = roads.features.filter((f) => f.properties.class === "major" && f.geometry.type === "LineString")
let roadD = ""
for (const line of chain(majors.map((f) => f.geometry.coordinates.map(toSvg).map(snap)))) {
  const pts = simplifyLine(line, 4)
  const length = pts.reduce((sum, p, i) => (i === 0 ? 0 : sum + Math.hypot(p[0] - pts[i - 1]![0], p[1] - pts[i - 1]![1])), 0)
  if (length >= 6) roadD += pathOf(pts, false)
}

const w = Math.round((SHELL_BOUNDS.maxX - SHELL_BOUNDS.minX) / UNIT)
const h = Math.round((SHELL_BOUNDS.maxY - SHELL_BOUNDS.minY) / UNIT)
const svg = [
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" preserveAspectRatio="xMidYMid meet" aria-hidden="true">`,
  `<path fill="${SHELL_COLORS.land}" fill-rule="evenodd" d="${landD}"/>`,
  `<path fill="${SHELL_COLORS.green}" d="${greenD}"/>`,
  `<path fill="${SHELL_COLORS.urban}" d="${urbanD}"/>`,
  `<path fill="none" stroke="${SHELL_COLORS.road}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="${roadD}"/>`,
  `</svg>`
].join("")
await Bun.write(`${root}src/web/shell.svg`, svg)
console.log(`shell.svg: ${(svg.length / 1024).toFixed(1)} KB, ${(Bun.gzipSync(svg).length / 1024).toFixed(1)} KB gzipped`)
