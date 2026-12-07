/**
 * The message bridge between a native shell (the iOS app, `ios/`) and the
 * embedded map (`embed/index.html`). Both directions are plain JSON objects
 * with a `type`; positions are game metres.
 *
 * Native → map: `window.atlasBridge.receive(command)`.
 * Map → native: `window.webkit.messageHandlers.atlas.postMessage(event)`
 * (or, in a plain browser, a `atlas-event` CustomEvent on `window`).
 *
 * The iOS side encodes and decodes the same shapes (`ios/LeonidaAtlas/Bridge`);
 * `ios/LeonidaAtlasTests/Fixtures/bridge.json` holds examples both test suites read.
 */

export type Point = { readonly x: number; readonly y: number }
export type Insets = { readonly top: number; readonly right: number; readonly bottom: number; readonly left: number }
/** A highlighted place; without a colour it takes the theme's signal. */
export type BridgeMarker = { readonly id: string; readonly name: string; readonly x: number; readonly y: number; readonly color?: string; readonly label: boolean }

export type Command =
  | { readonly type: "flyTo"; readonly x: number; readonly y: number; readonly zoom: number | null }
  | { readonly type: "fit"; readonly points: ReadonlyArray<Point>; readonly maxZoom: number | null }
  | { readonly type: "reset" }
  | { readonly type: "setMarkers"; readonly markers: ReadonlyArray<BridgeMarker> }
  | { readonly type: "setRoute"; readonly points: ReadonlyArray<readonly [number, number]> }
  | { readonly type: "setFound"; readonly ids: ReadonlyArray<string> }
  | { readonly type: "setLayers"; readonly layers: ReadonlyArray<string> | null }
  | { readonly type: "setSelected"; readonly id: string | null }
  | { readonly type: "setDim"; readonly dim: boolean }
  | { readonly type: "setMe"; readonly me: Point | null }
  | { readonly type: "tilt"; readonly on: boolean }
  | { readonly type: "setInsets"; readonly insets: Insets }
  /** Switches the map to a theme (src/theme/themes) live; an unknown id falls back to the default. */
  | { readonly type: "setTheme"; readonly theme: string }

export type PlaceRef = {
  readonly id: string
  readonly name: string
  readonly category: string
  readonly categoryName: string
  readonly layer: string
  readonly color: string
  readonly x: number
  readonly y: number
}

export type Event =
  | { readonly type: "ready"; readonly version: number }
  | { readonly type: "firstFrame" }
  | { readonly type: "tapPlace"; readonly place: PlaceRef }
  | { readonly type: "tapMap"; readonly x: number; readonly y: number }
  | { readonly type: "longPress"; readonly place: PlaceRef | null; readonly x: number; readonly y: number }
  | { readonly type: "moveStart"; readonly byUser: boolean }
  | { readonly type: "camera"; readonly x: number; readonly y: number; readonly zoom: number; readonly pitch: number; readonly tilted: boolean }
  | { readonly type: "error"; readonly message: string }

/** Bumped when a command or event changes shape; the app checks it on `ready`. */
export const PROTOCOL_VERSION = 1

// ---------------------------------------------------------------- decoding

type Json = Record<string, unknown>

const isObject = (u: unknown): u is Json => typeof u === "object" && u !== null && !Array.isArray(u)
const isNum = (u: unknown): u is number => typeof u === "number" && Number.isFinite(u)
const isStr = (u: unknown): u is string => typeof u === "string"
const isPoint = (u: unknown): u is Point => isObject(u) && isNum(u.x) && isNum(u.y)
const isPair = (u: unknown): u is readonly [number, number] => Array.isArray(u) && u.length === 2 && isNum(u[0]) && isNum(u[1])
const isMarker = (u: unknown): u is BridgeMarker =>
  isObject(u) && isStr(u.id) && isStr(u.name) && isNum(u.x) && isNum(u.y) && (u.color === undefined || isStr(u.color)) && typeof u.label === "boolean"
const isInsets = (u: unknown): u is Insets => isObject(u) && isNum(u.top) && isNum(u.right) && isNum(u.bottom) && isNum(u.left)
const optNum = (u: unknown): number | null | undefined => (u === undefined || u === null ? null : isNum(u) ? u : undefined)
const arrayOf = <A>(u: unknown, is: (v: unknown) => v is A): ReadonlyArray<A> | undefined => (Array.isArray(u) && u.every(is) ? u : undefined)

/** A command from the native side, checked; `null` (with nothing done) when it is malformed. */
export const decodeCommand = (input: unknown): Command | null => {
  const u = typeof input === "string" ? safeParse(input) : input
  if (!isObject(u) || !isStr(u.type)) return null
  switch (u.type) {
    case "flyTo": {
      const zoom = optNum(u.zoom)
      return isNum(u.x) && isNum(u.y) && zoom !== undefined ? { type: "flyTo", x: u.x, y: u.y, zoom } : null
    }
    case "fit": {
      const points = arrayOf(u.points, isPoint)
      const maxZoom = optNum(u.maxZoom)
      return points && maxZoom !== undefined ? { type: "fit", points, maxZoom } : null
    }
    case "reset":
      return { type: "reset" }
    case "setMarkers": {
      const markers = arrayOf(u.markers, isMarker)
      return markers ? { type: "setMarkers", markers } : null
    }
    case "setRoute": {
      const points = arrayOf(u.points, isPair)
      return points ? { type: "setRoute", points } : null
    }
    case "setFound": {
      const ids = arrayOf(u.ids, isStr)
      return ids ? { type: "setFound", ids } : null
    }
    case "setLayers": {
      if (u.layers === null) return { type: "setLayers", layers: null }
      const layers = arrayOf(u.layers, isStr)
      return layers ? { type: "setLayers", layers } : null
    }
    case "setSelected":
      return u.id === null || isStr(u.id) ? { type: "setSelected", id: u.id } : null
    case "setDim":
      return typeof u.dim === "boolean" ? { type: "setDim", dim: u.dim } : null
    case "setMe":
      return u.me === null ? { type: "setMe", me: null } : isPoint(u.me) ? { type: "setMe", me: { x: u.me.x, y: u.me.y } } : null
    case "tilt":
      return typeof u.on === "boolean" ? { type: "tilt", on: u.on } : null
    case "setInsets":
      return isInsets(u.insets) ? { type: "setInsets", insets: u.insets } : null
    case "setTheme":
      return isStr(u.theme) ? { type: "setTheme", theme: u.theme } : null
    default:
      return null
  }
}

const safeParse = (text: string): unknown => {
  try {
    return JSON.parse(text)
  } catch {
    return null
  }
}

/** A place reference for an event: positions rounded to the metre, the id without the `place:` prefix. */
export const placeRef = (hit: { readonly name: string; readonly category: string; readonly categoryName: string; readonly layer: string; readonly color: string; readonly x: number; readonly y: number }, id: string): PlaceRef => ({
  id: id.replace(/^place:/, ""),
  name: hit.name,
  category: hit.category,
  categoryName: hit.categoryName,
  layer: hit.layer,
  color: hit.color,
  x: Math.round(hit.x),
  y: Math.round(hit.y)
})
