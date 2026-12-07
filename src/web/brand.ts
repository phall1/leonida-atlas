/**
 * The Atlas mark as SVG: a diamond (the map's waypoint) in sodium amber on
 * night (DESIGN.md), solid, no glow. One source for the favicon, the app
 * icons and the iOS launch screens (`bun src/web/brand-icons.ts` renders the
 * PNGs into public/icons).
 */
export const INK = "#0b1311"
export const SODIUM = "#ffae1a"

/**
 * The mark on a square of `size` units. `inset` is the share of the square
 * kept clear around the diamond: maskable icons need the art inside the
 * centre 80% circle, so they use a larger inset.
 */
export const markSvg = (size: number, options: { readonly inset?: number; readonly radius?: number; /** Ignored: the mark has no glow. */ readonly glow?: boolean } = {}) => {
  const inset = options.inset ?? 0.2
  const c = size / 2
  const r = c * (1 - inset * 2)
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}" width="${size}" height="${size}">` +
    `<rect width="${size}" height="${size}" rx="${options.radius ?? 0}" fill="${INK}"/>` +
    `<path d="M${c} ${c - r}L${c + r} ${c}L${c} ${c + r}L${c - r} ${c}Z" fill="${SODIUM}"/>` +
    `<path d="M${c} ${c - r * 0.42}L${c + r * 0.42} ${c}L${c} ${c + r * 0.42}L${c - r * 0.42} ${c}Z" fill="${INK}" fill-opacity=".9"/>` +
    `</svg>`
}

/** A launch screen: ink, the mark a little above centre. */
export const splashSvg = (width: number, height: number) => {
  const m = Math.round(Math.min(width, height) * 0.28)
  const x = Math.round((width - m) / 2)
  const y = Math.round(height * 0.42 - m / 2)
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">` +
    `<rect width="${width}" height="${height}" fill="${INK}"/>` +
    `<svg x="${x}" y="${y}" width="${m}" height="${m}" viewBox="0 0 ${m} ${m}">${markSvg(m, { inset: 0.12, glow: false }).replace(/^<svg[^>]*>|<\/svg>$/g, "").replace(/<rect[^>]*\/>/, "")}</svg>` +
    `</svg>`
}

/** iOS launch screens, by device: CSS size and pixel ratio (portrait). */
export const SPLASHES: ReadonlyArray<{ readonly w: number; readonly h: number; readonly dpr: number }> = [
  { w: 375, h: 667, dpr: 2 },
  { w: 375, h: 812, dpr: 3 },
  { w: 390, h: 844, dpr: 3 },
  { w: 393, h: 852, dpr: 3 },
  { w: 414, h: 896, dpr: 2 },
  { w: 428, h: 926, dpr: 3 },
  { w: 430, h: 932, dpr: 3 }
]

export const splashName = (s: { readonly w: number; readonly h: number; readonly dpr: number }) => `/icons/splash-${s.w * s.dpr}x${s.h * s.dpr}.png`

/** The `<link>` tags for the launch screens. */
export const splashLinks = () =>
  SPLASHES.map((s) =>
    `<link rel="apple-touch-startup-image" media="(device-width: ${s.w}px) and (device-height: ${s.h}px) and (-webkit-device-pixel-ratio: ${s.dpr}) and (orientation: portrait)" href="${splashName(s)}" />`
  ).join("")
