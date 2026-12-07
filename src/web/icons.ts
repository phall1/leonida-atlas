/**
 * Category glyphs: one set of line drawings (24×24, round caps and joins,
 * drawn here, no third-party art), used everywhere a category shows: the map
 * (rasterised into the WebGL atlas), the layer list, results, cards and the
 * hunt. DESIGN.md, "Glyphs": monochrome by default, stroked, never on a filled
 * coloured disc. The panel draws them as a CSS mask, so they take the text
 * colour; colour is set only where it means something (an active layer).
 */

type Glyph = { readonly path: string }

const g = (path: string): Glyph => ({ path })

const STAR = g("M12 3.6l2.5 5.3 5.8.7-4.3 4 1.1 5.8L12 16.6l-5.1 2.8 1.1-5.8-4.3-4 5.8-.7z")
const ROCKET = g("M12 3c2.6 2 4 5 4 8.2V15l2 2v3l-3.5-1.5h-5L6 20v-3l2-2v-3.8C8 8 9.4 5 12 3zM12 8.6a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2z")
const DOLLAR = g("M15.6 8.2c-.7-1.3-2-2-3.6-2-2 0-3.6 1.1-3.6 2.7 0 3.7 7.5 2 7.5 5.8 0 1.8-1.7 3-4 3-1.7 0-3.1-.7-3.8-2.1M12 3.8v2.4M12 17.7v2.5")
const SKULL = g("M12 3.5a7.5 7.5 0 0 0-7.5 7.5c0 2.4 1.1 4.2 2.8 5.3V20h9.4v-3.7c1.7-1.1 2.8-2.9 2.8-5.3A7.5 7.5 0 0 0 12 3.5zM8.2 11.6a1.3 1.3 0 1 0 2.6 0 1.3 1.3 0 1 0-2.6 0zM13.2 11.6a1.3 1.3 0 1 0 2.6 0 1.3 1.3 0 1 0-2.6 0zM10.5 20v-2M13.5 20v-2")
const BAG = g("M5.2 8h13.6l-1 12H6.2zM9 10V7a3 3 0 0 1 6 0v3")
const CUP = g("M5 8h11v5a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 9.5h1.5a2.5 2.5 0 0 1 0 5H16M4 20.2h13")
const WRENCH = g("M14.6 4a5 5 0 0 0-4.7 6.8L4 16.7 7.3 20l5.9-5.9A5 5 0 0 0 20 9.4l-3 3-2.7-.7-.7-2.7 3-3a5 5 0 0 0-2-.6z")
const CAR = g("M4 16.5v-4l2-4.5h12l2 4.5v4zM4 16.5v2.2h2.6v-2.2M17.4 16.5v2.2H20v-2.2M4 12.5h16M7.6 14.6h.01M16.4 14.6h.01")
const BUS = g("M6 3.5h12a1 1 0 0 1 1 1V17H5V4.5a1 1 0 0 1 1-1zM5 11h14M7.6 17v2.6M16.4 17v2.6M8.4 14h.01M15.6 14h.01")
const BALL = g("M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c2.4 2.3 3.6 5.3 3.6 8.5s-1.2 6.2-3.6 8.5M12 3.5C9.6 5.8 8.4 8.8 8.4 12s1.2 6.2 3.6 8.5")
const FLAG = g("M6 21V3.8M6 4.5h11.5L15 8.7l2.5 4.2H6")
const ALERT = g("M12 4l8.8 15.4H3.2zM12 10v4.4M12 17h.01")
const QUESTION = g("M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM9.6 9.6a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1.1 1-1.1 1.8v.4M12 16.6h.01")
const PIN = g("M12 21s-6.5-6.1-6.5-11a6.5 6.5 0 0 1 13 0c0 4.9-6.5 11-6.5 11zM12 7.6a2.4 2.4 0 1 0 0 4.8 2.4 2.4 0 0 0 0-4.8z")
const COLUMNS = g("M3.5 9.5L12 4.2l8.5 5.3zM6.5 10v7.5M10 10v7.5M14 10v7.5M17.5 10v7.5M4.5 17.5h15M3.5 20.5h17")
const PAW = g("M12 12.6c-2.7 0-4.8 2.9-4.8 4.9 0 1.5 1.2 2.4 2.7 2.4.9 0 1.3-.5 2.1-.5s1.2.5 2.1.5c1.5 0 2.7-.9 2.7-2.4 0-2-2.1-4.9-4.8-4.9zM4 10.6a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM7.8 6.2a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM13 6.2a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0zM16.8 10.6a1.6 1.9 0 1 0 3.2 0 1.6 1.9 0 1 0-3.2 0z")
const CROSSHAIR = g("M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM12 2.5v5M12 16.5v5M2.5 12h5M16.5 12h5")
const HOUSE = g("M3.8 11.2L12 4l8.2 7.2M6 9.5V20h12V9.5M10 20v-5.5h4V20")
const PLANE = g("M10.4 3.8a1.6 1.6 0 0 1 3.2 0V9l7 4.4v2l-7-2.1v4.1l2 1.5v1.6L12 19.6l-3.6.9v-1.6l2-1.5v-4.1l-7 2.1v-2l7-4.4z")
const SAFE = g("M4 4h16v13.5H4zM6.5 17.5V20M17.5 17.5V20M12 7.3a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM12 10.8h.01")
const GEM = g("M6.5 4h11l3.5 5-9 11L3 9zM3 9h18M9.6 4L8.2 9 12 20l3.8-11-1.4-5")
const UFO = g("M12 6.5a4.5 4.5 0 0 0-4.4 3.6C4.8 10.7 3 11.8 3 13c0 2 4 3.5 9 3.5s9-1.5 9-3.5c0-1.2-1.8-2.3-4.6-2.9A4.5 4.5 0 0 0 12 6.5zM7.2 19.8l1-2.2M16.8 19.8l-1-2.2")

/** One glyph per layer (`l:<layer>`), and sharper ones for highlight categories (`c:<category>`). */
export const GLYPHS: Record<string, Glyph> = {
  "l:collectibles": STAR,
  "l:stunts": ROCKET,
  "l:robberies": DOLLAR,
  "l:crime": SKULL,
  "l:shops": BAG,
  "l:food": CUP,
  "l:vehicle-services": WRENCH,
  "l:vehicles": CAR,
  "l:transit": BUS,
  "l:activities": BALL,
  "l:racing": FLAG,
  "l:encounters": ALERT,
  "l:mysteries": QUESTION,
  "l:amenities": PIN,
  "l:landmarks": COLUMNS,
  "l:wildlife": PAW,
  "c:gun-stores": CROSSHAIR,
  "c:keypad-safes": SAFE,
  "c:high-end-jewelry-stores": GEM,
  "c:luxury-watches": GEM,
  "c:landmark-safehouses": HOUSE,
  "c:purchasable-garages": HOUSE,
  "c:landmark-airports": PLANE,
  "c:landmark-racetracks": FLAG,
  "c:ufo-abduction": UFO,
  "c:presidential-bunkers": SKULL,
  "c:kentons-treasures": GEM
}

export const glyphFor = (category: string, layer: string): Glyph => GLYPHS[`c:${category}`] ?? GLYPHS[`l:${layer}`] ?? PIN

/**
 * Stroke widths in glyph units are the theme's (`glyph.panelStroke`, about
 * 1.6 in the panel at 16-20 px; `glyph.mapStroke`, heavier on the map, where
 * glyphs sit smaller). The mask's own colour is irrelevant: it is only alpha.
 */
const svg = (glyph: Glyph, stroke: number) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round"><path d="${glyph.path}"/></svg>`

/** The glyph as a CSS mask for a `.glyph` element, which paints it in `currentColor`. */
export const glyphMask = (glyph: Glyph, stroke: number) => `--glyph:url("data:image/svg+xml,${encodeURIComponent(svg(glyph, stroke))}")`

/**
 * Every category's glyph as a white stroke mask in one square atlas, for the
 * WebGL blips: each cell spans the blip's disc (radius 10.6 around 12 in the
 * 24-unit blip), and `index` maps a category (by position in `categories`) to its cell.
 */
export const glyphAtlas = (categories: ReadonlyArray<{ readonly id: string; readonly layer: string }>, stroke: number, cell = 64) => {
  const cells = new Map<Glyph, number>()
  const index = new Uint8Array(categories.length)
  categories.forEach((c, i) => {
    const glyph = glyphFor(c.id, c.layer)
    if (!cells.has(glyph)) cells.set(glyph, cells.size)
    index[i] = cells.get(glyph)!
  })
  const cols = Math.max(1, Math.ceil(Math.sqrt(cells.size)))
  const atlas = document.createElement("canvas")
  atlas.width = cols * cell
  atlas.height = cols * cell
  const ctx = atlas.getContext("2d")!
  // A mask: white is coverage; the shader colours it with the layer's tone.
  ctx.strokeStyle = "white"
  ctx.lineCap = "round"
  ctx.lineJoin = "round"
  ctx.lineWidth = stroke
  for (const [glyph, i] of cells) {
    ctx.save()
    ctx.translate((i % cols) * cell, Math.floor(i / cols) * cell)
    ctx.scale(cell / 21.2, cell / 21.2)
    ctx.translate(-1.4, -1.4)
    // The glyph fills the middle 60% of the disc.
    ctx.translate(4.8, 4.8)
    ctx.scale(0.6, 0.6)
    ctx.stroke(new Path2D(glyph.path))
    ctx.restore()
  }
  return { atlas, cols, index }
}
