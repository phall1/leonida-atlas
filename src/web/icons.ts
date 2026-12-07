/**
 * Map blips: a coloured disc with a dark glyph, drawn here (no sprite sheet,
 * no third-party art). The map rasterises them on a canvas; the panel uses
 * the same shapes as SVG. Glyphs are 24×24 filled paths (even-odd) or a
 * single character.
 */

type Glyph = { readonly path: string } | { readonly text: string }

const p = (path: string): Glyph => ({ path })
const t = (text: string): Glyph => ({ text })

const STAR = p("M12 2.5l2.8 6.3 6.9.6-5.2 4.6 1.6 6.8L12 17.3l-6.1 3.5 1.6-6.8-5.2-4.6 6.9-.6z")
const CAR = p("M3.5 17.5v-4.6L5.6 7.3c.3-.8 1-1.3 1.9-1.3h9c.9 0 1.6.5 1.9 1.3l2.1 5.6v4.6h-2.4v1.8h-2.6v-1.8H8.5v1.8H5.9v-1.8zM6.4 11.6h11.2l-1.3-3.6H7.7zM7.3 15.6a1.3 1.3 0 1 0 0-2.6 1.3 1.3 0 0 0 0 2.6zM16.7 15.6a1.3 1.3 0 1 0 0-2.6 1.3 1.3 0 0 0 0 2.6z")
const CROSSHAIR = p("M11 1.5h2v5h-2zM11 17.5h2v5h-2zM1.5 11h5v2h-5zM17.5 11h5v2h-5zM12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zm0 2.4a4.6 4.6 0 1 1 0 9.2 4.6 4.6 0 0 1 0-9.2zM12 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z")
const WRENCH = p("M14.7 3.2a5.6 5.6 0 0 0-5.3 7.4L3 17a2.1 2.1 0 0 0 3 3l6.4-6.4a5.6 5.6 0 0 0 7.4-5.3l-.1-.9-3 3-2.9-.6-.6-2.9 3-3z")
const HOUSE = p("M12 2.8l9.5 8.4h-2.8v9.3h-5v-6h-3.4v6h-5v-9.3H2.5z")
const PLANE = p("M21.5 15.8v-2.1l-7.9-4.9V3.6a1.6 1.6 0 0 0-3.2 0v5.2l-7.9 4.9v2.1l7.9-2.5v5.1l-2.1 1.5v1.6l3.7-1 3.7 1v-1.6l-2.1-1.5v-5.1z")
const FLAG = p("M5 2.5h2v19H5zM8.5 3.5h11.5l-3 4.5 3 4.5H8.5z")
const PAW = p("M12 11.5c3.1 0 5.6 3.4 5.6 5.7 0 2-1.8 2.8-3.4 2.8-1 0-1.4-.5-2.2-.5s-1.2.5-2.2.5c-1.6 0-3.4-.8-3.4-2.8 0-2.3 2.5-5.7 5.6-5.7zM5.4 6.9a2.1 2.5 0 1 1 0 5 2.1 2.5 0 0 1 0-5zM9.3 2.6a2.1 2.6 0 1 1 0 5.2 2.1 2.6 0 0 1 0-5.2zM14.7 2.6a2.1 2.6 0 1 1 0 5.2 2.1 2.6 0 0 1 0-5.2zM18.6 6.9a2.1 2.5 0 1 1 0 5 2.1 2.5 0 0 1 0-5z")
const SKULL = p("M12 2.5a8.3 8.3 0 0 0-8.3 8.3c0 2.7 1.3 4.7 3.1 5.9v3.8h10.4v-3.8c1.8-1.2 3.1-3.2 3.1-5.9A8.3 8.3 0 0 0 12 2.5zM8.6 9.8a1.9 1.9 0 1 1 0 3.8 1.9 1.9 0 0 1 0-3.8zM15.4 9.8a1.9 1.9 0 1 1 0 3.8 1.9 1.9 0 0 1 0-3.8zM11 15.2h2v2.2h-2z")
const BAG = p("M4.5 8h15l-1.2 13.5H5.7zM8.3 8V6.6a3.7 3.7 0 0 1 7.4 0V8h-2V6.6a1.7 1.7 0 0 0-3.4 0V8z")
const CUP = p("M4 6.5h12.5v6.2a5.6 5.6 0 0 1-5.6 5.6H9.6A5.6 5.6 0 0 1 4 12.7zM16.5 8h1.6a3.4 3.4 0 0 1 0 6.8h-1.9v-2h1.9a1.4 1.4 0 0 0 0-2.8h-1.6zM3 19.5h15v2H3z")
const ROCKET = p("M12 1.8c3 2.3 4.6 5.8 4.6 9.4v4.5l2.6 2.6v3.2l-4.4-1.6H9.2l-4.4 1.6v-3.2l2.6-2.6v-4.5c0-3.6 1.6-7.1 4.6-9.4zM12 7.2a2 2 0 1 0 0 4 2 2 0 0 0 0-4z")
const BUS = p("M5 3h14a1 1 0 0 1 1 1v14h-1.5v2.5h-3V18h-7v2.5h-3V18H4V4a1 1 0 0 1 1-1zM6.3 5.4v5.4h11.4V5.4zM7.6 13.4a1.3 1.3 0 1 0 0 2.6 1.3 1.3 0 0 0 0-2.6zM16.4 13.4a1.3 1.3 0 1 0 0 2.6 1.3 1.3 0 0 0 0-2.6z")
const BALL = p("M12 2.5a9.5 9.5 0 1 0 0 19 9.5 9.5 0 0 0 0-19zM12 4.6c1.4 1.9 2.2 4.4 2.3 6.4h5.1A7.4 7.4 0 0 0 12 4.6zm0 0A7.4 7.4 0 0 0 4.6 11h5.1c.1-2 .9-4.5 2.3-6.4z")
const PIN = p("M12 2a7 7 0 0 0-7 7c0 5.2 7 13 7 13s7-7.8 7-13a7 7 0 0 0-7-7zm0 4.4a2.6 2.6 0 1 1 0 5.2 2.6 2.6 0 0 1 0-5.2z")
const SAFE = p("M3.5 3.5h17v15h-1.8v2h-2.6v-2H7.9v2H5.3v-2H3.5zM12 6.6a4.4 4.4 0 1 0 0 8.8 4.4 4.4 0 0 0 0-8.8zm0 2.6a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6z")
const DIAMOND = p("M6.2 3.5h11.6l4.2 5.6L12 21 2 9.1zM8.6 9.2L12 17.2l3.4-8z")
const UFO = p("M12 5a5 5 0 0 0-5 4.7C3.9 10.4 2 11.7 2 13.2c0 2.3 4.5 4.1 10 4.1s10-1.8 10-4.1c0-1.5-1.9-2.8-5-3.5A5 5 0 0 0 12 5zM5.5 18.2h2.2l-1 3h-2.2zM16.3 18.2h2.2l1 3h-2.2z")

/** One glyph per layer (`l:<layer>`), and sharper ones for highlight categories (`c:<category>`). */
export const GLYPHS: Record<string, Glyph> = {
  "l:collectibles": STAR,
  "l:stunts": ROCKET,
  "l:robberies": t("$"),
  "l:crime": SKULL,
  "l:shops": BAG,
  "l:food": CUP,
  "l:vehicle-services": WRENCH,
  "l:vehicles": CAR,
  "l:transit": BUS,
  "l:activities": BALL,
  "l:racing": FLAG,
  "l:encounters": t("!"),
  "l:mysteries": t("?"),
  "l:amenities": PIN,
  "l:landmarks": PIN,
  "l:wildlife": PAW,
  "c:gun-stores": CROSSHAIR,
  "c:keypad-safes": SAFE,
  "c:high-end-jewelry-stores": DIAMOND,
  "c:luxury-watches": DIAMOND,
  "c:landmark-safehouses": HOUSE,
  "c:purchasable-garages": HOUSE,
  "c:landmark-airports": PLANE,
  "c:landmark-racetracks": FLAG,
  "c:ufo-abduction": UFO,
  "c:presidential-bunkers": SKULL,
  "c:kentons-treasures": DIAMOND
}

export const glyphFor = (category: string, layer: string): Glyph => GLYPHS[`c:${category}`] ?? GLYPHS[`l:${layer}`] ?? STAR

const INK = "#071015"

/** The blip as SVG markup (for the panel). */
export const blipSvg = (glyph: Glyph, color: string) => {
  const inner = "path" in glyph
    ? `<path transform="translate(4.8 4.8) scale(.6)" fill="${INK}" fill-rule="evenodd" d="${glyph.path}"/>`
    : `<text x="12" y="16.6" text-anchor="middle" font-family="system-ui,sans-serif" font-weight="800" font-size="13" fill="${INK}">${glyph.text}</text>`
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10.6" fill="${color}" stroke="${INK}" stroke-width="1.6"/>${inner}</svg>`
}

export const blipDataUrl = (glyph: Glyph, color: string) => `url("data:image/svg+xml,${encodeURIComponent(blipSvg(glyph, color))}")`

/** The blip as pixels for `map.addImage`, at device resolution. */
export const blipImage = (glyph: Glyph, color: string, size: number, ratio: number) => {
  const px = Math.round(size * ratio)
  const canvas = document.createElement("canvas")
  canvas.width = px
  canvas.height = px
  const ctx = canvas.getContext("2d")!
  ctx.scale(px / 24, px / 24)
  ctx.beginPath()
  ctx.arc(12, 12, 10.6, 0, Math.PI * 2)
  ctx.fillStyle = color
  ctx.fill()
  ctx.lineWidth = 1.6
  ctx.strokeStyle = INK
  ctx.stroke()
  ctx.fillStyle = INK
  if ("path" in glyph) {
    ctx.translate(4.8, 4.8)
    ctx.scale(0.6, 0.6)
    ctx.fill(new Path2D(glyph.path), "evenodd")
  } else {
    ctx.font = "800 13px system-ui, sans-serif"
    ctx.textAlign = "center"
    ctx.textBaseline = "middle"
    ctx.fillText(glyph.text, 12, 12.8)
  }
  return ctx.getImageData(0, 0, px, px)
}

/**
 * Every category's glyph as a white mask in one square atlas, for the WebGL
 * blips: each cell spans the blip's disc, and `index` maps a category (by
 * position in `categories`) to its cell.
 */
export const glyphAtlas = (categories: ReadonlyArray<{ readonly id: string; readonly layer: string }>, cell = 64) => {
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
  ctx.fillStyle = "#ffffff"
  for (const [glyph, i] of cells) {
    ctx.save()
    ctx.translate((i % cols) * cell, Math.floor(i / cols) * cell)
    // The cell spans the disc (radius 10.6 around 12 in the 24-unit blip).
    ctx.scale(cell / 21.2, cell / 21.2)
    ctx.translate(-1.4, -1.4)
    if ("path" in glyph) {
      ctx.translate(4.8, 4.8)
      ctx.scale(0.6, 0.6)
      ctx.fill(new Path2D(glyph.path), "evenodd")
    } else {
      ctx.font = "800 13px system-ui, sans-serif"
      ctx.textAlign = "center"
      ctx.textBaseline = "middle"
      ctx.fillText(glyph.text, 12, 12.8)
    }
    ctx.restore()
  }
  return { atlas, cols, index }
}
