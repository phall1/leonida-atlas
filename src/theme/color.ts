/**
 * The colour values a theme may use, and the arithmetic on them. A theme
 * colour is plain CSS: `#rrggbb`, or `rgb(r, g, b)` / `rgba(r, g, b, a)` with
 * channels 0-255 (fractions allowed, so a shader constant survives exactly).
 * The same string goes into CSS, the 2D canvas, WebGL and the iOS theme.
 */

/** Channels 0-255 and alpha 0-1. */
export type Rgba = readonly [number, number, number, number]

const HEX = /^#([0-9a-f]{6})$/i
const FUNC = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)$/i

/** Whether `value` is a colour a theme may use. */
export const isColor = (value: string) => {
  if (HEX.test(value)) return true
  const m = FUNC.exec(value)
  if (!m) return false
  const [r, g, b] = [m[1], m[2], m[3]].map(Number)
  const a = m[4] === undefined ? 1 : Number(m[4])
  return [r!, g!, b!].every((c) => c >= 0 && c <= 255) && a >= 0 && a <= 1 && (m[0]!.startsWith("rgba") ? m[4] !== undefined : m[4] === undefined)
}

export const parseColor = (value: string): Rgba => {
  const hex = HEX.exec(value)
  if (hex) {
    const n = Number.parseInt(hex[1]!, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1]
  }
  const m = FUNC.exec(value)
  if (!m) throw new Error(`Not a theme colour: ${value}`)
  return [Number(m[1]), Number(m[2]), Number(m[3]), m[4] === undefined ? 1 : Number(m[4])]
}

/** 0-1 channels for WebGL (alpha dropped). */
export const rgb01 = (value: string): [number, number, number] => {
  const [r, g, b] = parseColor(value)
  return [r / 255, g / 255, b / 255]
}

/** The colour at `alpha`, as CSS (for the 2D canvas). */
export const withAlpha = (value: string, alpha: number) => {
  const [r, g, b] = parseColor(value)
  return `rgba(${r},${g},${b},${alpha})`
}

const channelHex = (c: number) => Math.round(c).toString(16).padStart(2, "0")

/** `#rrggbb`, channels rounded (alpha dropped). */
export const toHex = (value: string) => {
  const [r, g, b] = parseColor(value)
  return `#${channelHex(r)}${channelHex(g)}${channelHex(b)}`
}

/**
 * `color` at `alpha` over `base`, as one opaque `#rrggbb`. Roads draw opaque:
 * where two segments overlap (every join), a translucent stroke would darken into beads.
 */
export const over = (color: string, alpha: number, base: string) => {
  const a = parseColor(color)
  const b = parseColor(base)
  const ch = (i: 0 | 1 | 2) => Math.round(a[i] * alpha + b[i] * (1 - alpha))
  return `#${channelHex(ch(0))}${channelHex(ch(1))}${channelHex(ch(2))}`
}

/** A translucent colour flattened onto an opaque one, as it is seen. */
export const flatten = (value: string, base: string) => {
  const [, , , a] = parseColor(value)
  return over(toHex(value), a, base)
}

const linear = (c: number) => {
  const v = c / 255
  return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
}

/** WCAG relative luminance of an opaque colour. */
export const luminance = (value: string) => {
  const [r, g, b] = parseColor(value)
  return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/** WCAG contrast ratio of `fg` on `bg`; a translucent `fg` is flattened onto `bg` first. */
export const contrast = (fg: string, bg: string) => {
  const front = luminance(flatten(fg, bg))
  const back = luminance(bg)
  const [hi, lo] = front > back ? [front, back] : [back, front]
  return (hi + 0.05) / (lo + 0.05)
}
