/**
 * How the engine draws the island in a theme: the theme's map colours
 * (src/theme), and the line widths by zoom, which are the same in every theme.
 */
import { over } from "../theme/color.ts"
import type { PageTheme } from "../theme/css.ts"
import type { Style } from "./engine/gl.ts"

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

export const mapStyle = (theme: PageTheme): Style => {
  const m = theme.map
  const { major, minor, track, path } = m.roads
  // Roads draw opaque over the land (color.ts, `over`): a translucent stroke would bead at every join.
  const onLand = (color: string, opacity: number) => (opacity >= 1 ? color : over(color, opacity, m.land))
  return {
    water: m.water,
    land: m.land,
    cover: { urban: m.cover.urban, vegetation: m.cover.vegetation, sand: m.cover.sand, wetland: m.cover.wetland },
    shallows: m.shallows,
    shoreline: m.shoreline,
    shorelineStrength: m.shorelineStrength,
    horizon: m.horizon,
    fog: m.fog,
    shading: m.shading,
    lines: {
      coast: { color: m.coast.color, alpha: m.coast.opacity, width: widths([9, 0.8], [14, 1.6], [18, 2.4]), minZoom: 0 },
      path: { color: onLand(path.color, path.opacity), alpha: 1, width: widths([14, 1], [18, 2]), minZoom: 14.5, dash: 6 },
      track: { color: onLand(track.color, track.opacity), alpha: 1, width: widths([13, 0.7], [16, 1.6], [19, 4]), minZoom: 13 },
      minor: {
        color: onLand(minor.color, minor.opacity),
        alpha: 1,
        width: widths([12, 0.5], [15, 1.8], [18, 7], [19.5, 12]),
        minZoom: 12.2,
        casing: { color: minor.casing, width: 1.4, minZoom: 15 }
      },
      major: {
        color: onLand(major.color, major.opacity),
        alpha: 1,
        width: widths([9, 0.45], [12, 0.95], [15, 2.4], [18, 8], [19.5, 14]),
        minZoom: 0,
        casing: { color: major.casing, width: 1.8, minZoom: 13.2 },
        ...(major.glow > 0 ? { glow: { alpha: major.glow, width: 2.8, minZoom: 11.5 } } : {})
      }
    },
    route: { color: theme.ui.signal, casing: m.routeCasing },
    tones: theme.tones,
    places: m.places,
    signal: theme.ui.signal,
    onSignal: theme.ui.onSignal,
    labels: m.labels,
    fonts: theme.type,
    glyphStroke: theme.glyph.mapStroke
  }
}
