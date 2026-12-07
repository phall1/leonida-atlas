/**
 * The map alone, for a native shell: our WebGL engine (src/web/engine, used
 * as is) on a full-screen element, driven over the bridge in `protocol.ts`.
 * No panel, no HUD: the shell draws its own chrome and tells the
 * map how much of the screen it covers (`setInsets`).
 */
import { type Hit, MapEngine, type Padding } from "../web/engine/index.ts"
import { glyphAtlas } from "../web/icons.ts"
import { mapStyle } from "../web/mapStyle.ts"
import { MAP_BOUNDS, SHELL_BOUNDS } from "../web/shell.ts"
import { applyTheme, currentThemeId, onThemeChange, themeById } from "../web/theme.ts"
import world from "../web/world.json"
import { type Command, decodeCommand, type Event, type Insets, placeRef, PROTOCOL_VERSION } from "./protocol.ts"

type Native = { readonly webkit?: { readonly messageHandlers?: { readonly atlas?: { postMessage: (message: unknown) => void } } } }

const post = (event: Event) => {
  const handler = (globalThis as Native).webkit?.messageHandlers?.atlas
  if (handler) handler.postMessage(event)
  else globalThis.dispatchEvent(new CustomEvent("atlas-event", { detail: event }))
}

const node = document.getElementById("map")!
/** What the native chrome covers; until it says, a phone's search bar and peeking sheet. */
let insets: Insets = { top: 64, right: 6, bottom: 150, left: 6 }
const padding = (): Padding => ({ top: insets.top + 16, right: insets.right + 16, bottom: insets.bottom + 16, left: insets.left + 16 })

/** The latest state the shell asked for, re-applied once the packs (and the place ids) are in. */
const state = {
  layers: null as ReadonlyArray<string> | null,
  markers: [] as Extract<Command, { type: "setMarkers" }>["markers"],
  route: [] as Extract<Command, { type: "setRoute" }>["points"],
  found: [] as ReadonlyArray<string>,
  selected: null as string | null,
  dim: false,
  me: null as { x: number; y: number } | null
}

const origin = world.origin

/** Whether the last press already became a place peek (the engine's own long-press). */
let peeked = false

const engine: MapEngine = new MapEngine(node, {
  lo: `/world/${world.lo.file}`,
  hi: `/world/${world.hi.file}`,
  ids: `/world/${world.ids.file}`,
  // The theme the page booted in (`?theme=`, set by the app); `setTheme` switches it.
  style: mapStyle(themeById(currentThemeId())),
  bounds: MAP_BOUNDS,
  padding,
  glyphs: (categories, stroke) => glyphAtlas(categories, stroke),
  onFirstFrame: () => post({ type: "firstFrame" }),
  onMoveStart: (byUser) => {
    post({ type: "moveStart", byUser })
    watchCamera()
  },
  onLongPress: (hit, _sx, _sy) => {
    peeked = true
    void engine.idOf(hit).then((id) => post({ type: "longPress", place: id ? placeRef(hit, id) : null, x: Math.round(hit.x), y: Math.round(hit.y) }))
  },
  onTap: (hit, at) => {
    if (!hit) {
      post({ type: "tapMap", x: Math.round(at.x), y: Math.round(at.y) })
      return
    }
    void engine.idOf(hit).then((id) => {
      if (id) post({ type: "tapPlace", place: placeRef(hit, id) })
    })
  }
})
;(globalThis as { __atlasMap?: MapEngine }).__atlasMap = engine
engine.jumpToBounds(SHELL_BOUNDS, padding())
onThemeChange((theme) => engine.setStyle(mapStyle(theme)))

/** Loads the place-id table (the engine loads it lazily) so a selection can be ringed. */
const withIds = (fn: () => void) => {
  fn()
  void engine.idOf({ index: 0 } as Hit).then(fn)
}

const applyAll = () => {
  engine.setLayers(state.layers)
  engine.setDim(state.dim)
  engine.setMarkers(state.markers)
  engine.setMe(state.me)
  engine.setRoute(state.route)
  engine.setFound(state.found)
  withIds(() => engine.setSelected(state.selected))
}

const apply = (command: Command) => {
  switch (command.type) {
    case "flyTo":
      engine.flyTo(command, command.zoom ?? Math.max(engine.camera.zoom, 15), padding())
      return
    case "fit":
      engine.fitPoints(command.points, padding(), command.maxZoom ?? 15, 700)
      return
    case "reset":
      engine.fitPoints([{ x: SHELL_BOUNDS.minX, y: SHELL_BOUNDS.minY }, { x: SHELL_BOUNDS.maxX, y: SHELL_BOUNDS.maxY }], padding(), 12, 800)
      return
    case "setMarkers":
      state.markers = command.markers
      engine.setMarkers(command.markers)
      return
    case "setRoute":
      state.route = command.points
      engine.setRoute(command.points)
      return
    case "setFound":
      state.found = command.ids
      engine.setFound(command.ids)
      return
    case "setLayers":
      state.layers = command.layers
      engine.setLayers(command.layers)
      return
    case "setSelected":
      state.selected = command.id
      withIds(() => engine.setSelected(state.selected))
      return
    case "setDim":
      state.dim = command.dim
      engine.setDim(command.dim)
      return
    case "setMe":
      state.me = command.me
      engine.setMe(command.me)
      return
    case "tilt":
      if (engine.tilted !== command.on) engine.toggleTilt()
      watchCamera()
      return
    case "setInsets":
      insets = command.insets
      return
    case "setTheme":
      // The app owns the choice; the page only follows it (nothing kept in the web view's storage).
      applyTheme(command.theme, false)
      return
  }
}

/** Reports the camera once it comes to rest (after a gesture, a fling or a flight). */
let watching = 0
const watchCamera = () => {
  if (watching) return
  let last = ""
  let still = 0
  const step = () => {
    const c = engine.camera
    const key = `${c.x.toFixed(1)},${c.y.toFixed(1)},${c.zoom.toFixed(3)},${c.pitch.toFixed(3)}`
    still = key === last ? still + 1 : 0
    last = key
    if (still >= 8) {
      watching = 0
      post({ type: "camera", x: Math.round(c.x + origin.x), y: Math.round(c.y + origin.y), zoom: Math.round(c.zoom * 100) / 100, pitch: Math.round(c.pitch * 100) / 100, tilted: engine.tilted })
      return
    }
    watching = requestAnimationFrame(step)
  }
  watching = requestAnimationFrame(step)
}
node.addEventListener("pointerup", () => watchCamera())

/**
 * A finger held still on open ground: the engine peeks places, so the empty
 * press is reported here (the shell drops a pin there, "I'm here").
 */
const bindGroundPress = () => {
  let press: { id: number; x: number; y: number; timer: ReturnType<typeof setTimeout> } | null = null
  const cancel = () => {
    if (press) clearTimeout(press.timer)
    press = null
  }
  node.addEventListener("pointerdown", (e) => {
    cancel()
    if (e.pointerType === "mouse" || !e.isPrimary) return
    peeked = false
    const r = node.getBoundingClientRect()
    const x = e.clientX - r.left
    const y = e.clientY - r.top
    press = {
      id: e.pointerId,
      x,
      y,
      timer: setTimeout(() => {
        press = null
        if (peeked || engine.pick(x, y, 18)) return
        const [lx, ly] = engine.camera.unproject(x, y)
        post({ type: "longPress", place: null, x: Math.round(lx + origin.x), y: Math.round(ly + origin.y) })
      }, 520)
    }
  })
  node.addEventListener("pointermove", (e) => {
    if (!press || e.pointerId !== press.id) return
    const r = node.getBoundingClientRect()
    if (Math.hypot(e.clientX - r.left - press.x, e.clientY - r.top - press.y) > 8) cancel()
  })
  for (const type of ["pointerup", "pointercancel"] as const) node.addEventListener(type, cancel)
  // A second finger is a pinch, not a press.
  node.addEventListener("pointerdown", (e) => {
    if (!e.isPrimary) cancel()
  })
}
bindGroundPress()

/** The shell's entry point. Accepts a command object or its JSON text. */
const receive = (input: unknown): boolean => {
  const command = decodeCommand(input)
  if (!command) {
    post({ type: "error", message: `Unknown or malformed command: ${JSON.stringify(input)?.slice(0, 200)}` })
    return false
  }
  apply(command)
  return true
}
;(globalThis as { atlasBridge?: { receive: typeof receive; version: number } }).atlasBridge = { receive, version: PROTOCOL_VERSION }

void engine.load().then(applyAll, (error: unknown) => post({ type: "error", message: `The map packs did not load: ${String(error)}` }))
post({ type: "ready", version: PROTOCOL_VERSION })
