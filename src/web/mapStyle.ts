/** How the engine draws the island: the static shell's colours, line widths by zoom. */
import type { Style } from "./engine/gl.ts"
import { MAP_COLORS as C } from "./shell.ts"

/** Line width by zoom, growing exponentially between stops like a road on a real map. */
const widths = (...stops: Array<[number, number]>) => (zoom: number) => {
  if (zoom <= stops[0]![0]) return stops[0]![1]
  for (let i = 1; i < stops.length; i++) {
    const [z1, w1] = stops[i]!
    const [z0, w0] = stops[i - 1]!
    if (zoom <= z1) return w0 * (w1 / w0) ** ((zoom - z0) / (z1 - z0))
  }
  return stops[stops.length - 1]![1]
}

/**
 * `color` at `alpha` over the land, as one opaque colour. Roads draw opaque:
 * where two segments of a road overlap (every join), a translucent stroke
 * would darken into beads.
 */
const over = (color: string, alpha: number, base: string = C.land) => {
  const n = (hex: string) => Number.parseInt(hex.slice(1), 16)
  const a = n(color), b = n(base)
  const ch = (shift: number) => Math.round(((a >> shift) & 255) * alpha + ((b >> shift) & 255) * (1 - alpha))
  return `#${((ch(16) << 16) | (ch(8) << 8) | ch(0)).toString(16).padStart(6, "0")}`
}

export const MAP_STYLE: Style = {
  water: C.water,
  land: C.land,
  cover: { urban: C.urban, vegetation: C.green, sand: C.sand, wetland: C.wetland },
  lines: {
    coast: { color: "#3b6b7d", alpha: 0.55, width: widths([9, 0.8], [14, 1.6], [18, 2.4]), minZoom: 0 },
    path: { color: over(C.path, 0.9), alpha: 1, width: widths([14, 1], [18, 2]), minZoom: 14.5, dash: 6 },
    track: { color: over("#4a4936", 0.9), alpha: 1, width: widths([13, 0.7], [16, 1.6], [19, 4]), minZoom: 13 },
    minor: {
      color: C.minor,
      alpha: 1,
      width: widths([12, 0.5], [15, 1.8], [18, 7], [19.5, 12]),
      minZoom: 12.2,
      casing: { color: "#11171f", width: 1.4, minZoom: 15 }
    },
    major: {
      color: over(C.road, 0.82),
      alpha: 1,
      width: widths([9, 0.45], [12, 0.95], [15, 2.4], [18, 8], [19.5, 14]),
      minZoom: 0,
      casing: { color: "#0d1218", width: 1.8, minZoom: 13.2 },
      glow: { alpha: 0.07, width: 2.8, minZoom: 11.5 }
    }
  }
}
