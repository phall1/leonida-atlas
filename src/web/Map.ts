import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { type Hit, MapEngine, type Padding } from "./engine/index.ts"
import { buzz, HAPTIC } from "./haptics.ts"
import { glyphAtlas } from "./icons.ts"
import { mapStyle } from "./mapStyle.ts"
import { whenIdle } from "./pwa.ts"
import { DESKTOP_MIN_WIDTH, FIT_PADDING, FLY_HREF, iconMask, SHELL_BOUNDS } from "./shell.ts"
import { parseAt, worldHref } from "../world/handoff.ts"
import { currentThemeId, onThemeChange, themeById } from "./theme.ts"
import world from "./world.json"

/** What the map reports back to the app. */
export type MapEvent =
  | { readonly _tag: "ClickedPlace"; readonly id: string; readonly x: number; readonly y: number }
  | { readonly _tag: "ClickedMap"; readonly x: number; readonly y: number }

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
const MapLayer = Schema.Struct({ id: Schema.String, visible: Schema.Boolean })
/** A highlighted place, in the theme's signal colour; `label` false draws it unnamed (a car's other spawns, after the first). */
const Marker = Schema.Struct({ id: Schema.String, name: Schema.String, x: Schema.Finite, y: Schema.Finite, label: Schema.Boolean })

/**
 * The island view shows no places (DESIGN.md, "The first view"), unless the
 * player narrowed the map to a few layers: then those layers' highlights show
 * from the start, as small dots.
 */
const EARLY_MAX = 3
const narrowed = (layers: ReadonlyArray<{ readonly visible: boolean }>) => {
  const on = layers.filter((l) => l.visible).length
  return on > 0 && on <= EARLY_MAX
}

const isPhone = () =>globalThis.innerWidth < DESKTOP_MIN_WIDTH

/**
 * `?at=x,y,zoom,bearing,pitch`: the map opens on that camera (the 3D world's
 * "2D map" button links here). Read once at load, before the app tidies the address bar.
 */
const OPEN_AT = (() => {
  try {
    return parseAt(new URL(globalThis.location.href).searchParams.get("at"))
  } catch {
    return undefined
  }
})()

/** Straight to a `?at=` camera, over the first view. */
const openAt = (engine: MapEngine, at: NonNullable<typeof OPEN_AT>, node: HTMLElement) => {
  engine.camera.set({ ...at, x: at.x - world.origin.x, y: at.y - world.origin.y })
  engine.camera.update()
  engine.request()
  revealMap(node)
}

/** Space beside the panel on desktop, above the sheet on phones; the same as the static shell's. */
const padding = (): Padding => ({ ...(isPhone() ? FIT_PADDING.phone : FIT_PADDING.desktop) })

/** The phone sheet's visible height, as the sheet publishes it (src/web/Sheet.ts). */
const sheetHeight = () => Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--atlas-sheet-h")) || 0

/** Space above the phone sheet as it is now (routes), or as a card opens it (half the screen at least). */
const sheetPadding = (atLeastHalf: boolean): Padding => {
  if (!isPhone()) return padding()
  const sheet = Math.max(sheetHeight(), atLeastHalf ? globalThis.innerHeight * 0.56 : FIT_PADDING.phone.bottom)
  return { top: 72, right: 28, bottom: Math.round(sheet) + 20, left: 28 }
}
const focusPadding = () => sheetPadding(true)

/**
 * The static island (`#shell`, under the app) shows until the live map has
 * drawn its first view at exactly the same place; then the map fades in.
 */
const revealMap = (node: HTMLElement) => {
  if (!node.classList.contains("map-wait")) return
  node.classList.remove("map-wait")
  setTimeout(() => document.getElementById("shell")?.remove(), 600)
}

/**
 * The floating buttons over the map (brand, tilt, world, compass, zoom), as
 * boxes relative to the map, so labels never hide under them. Read outside
 * the frame loop: on resize, after changes, and once a second.
 */
const hudBoxes = (node: HTMLElement) => {
  const origin = node.getBoundingClientRect()
  return [...document.querySelectorAll<HTMLElement>(".hud-btn, .atlas-zoom")].flatMap((el) => {
    const r = el.getBoundingClientRect()
    if (r.width === 0 || r.height === 0 || getComputedStyle(el).opacity === "0") return []
    return [{ left: r.left - origin.left, top: r.top - origin.top, right: r.right - origin.left, bottom: r.bottom - origin.top }]
  })
}

/** A small HUD tooltip: name, then category, in the layer's colour. */
const makeTip = (node: HTMLElement) => {
  const tip = document.createElement("div")
  tip.className = "atlas-tip"
  // A visual echo of what the pointer is over; the same names are in the sheet for assistive tech.
  tip.setAttribute("aria-hidden", "true")
  node.appendChild(tip)
  let hideTimer: ReturnType<typeof setTimeout> | undefined
  const hide = () => tip.classList.remove("on")
  const show = (hit: Hit, x: number, y: number, ttl?: number, note?: string) => {
    tip.replaceChildren()
    const name = document.createElement("b")
    name.textContent = hit.name
    tip.appendChild(name)
    if (hit.categoryName) {
      const sub = document.createElement("span")
      sub.textContent = hit.categoryName
      sub.style.color = hit.color
      tip.appendChild(sub)
    }
    if (note) {
      const more = document.createElement("span")
      more.className = "atlas-tip-note"
      more.textContent = note
      tip.appendChild(more)
    }
    tip.classList.toggle("peek", note !== undefined)
    tip.style.setProperty("--tip-color", hit.color)
    const left = Math.min(Math.max(x, 80), node.clientWidth - 80)
    tip.style.transform = `translate(${Math.round(left)}px, ${Math.round(y - 16)}px) translate(-50%, -100%)`
    tip.classList.add("on")
    clearTimeout(hideTimer)
    if (ttl) hideTimer = setTimeout(hide, ttl)
  }
  return { show, hide }
}

/** Zoom buttons (desktop) and the tilt toggle that takes the map into 3D. */
const controls = (node: HTMLElement, engine: MapEngine) => {
  const box = document.createElement("div")
  box.className = "atlas-zoom"
  for (const [label, delta] of [["+", 1], ["−", -1]] as const) {
    const button = document.createElement("button")
    button.type = "button"
    button.textContent = label
    button.setAttribute("aria-label", delta > 0 ? "Zoom in" : "Zoom out")
    button.addEventListener("click", () => engine.zoomBy(delta))
    box.appendChild(button)
  }
  node.appendChild(box)
  const tilt = document.createElement("button")
  tilt.type = "button"
  tilt.className = "hud-btn atlas-tilt"
  tilt.textContent = "3D"
  tilt.setAttribute("aria-label", "Tilt the map into 3D")
  tilt.setAttribute("aria-pressed", "false")
  const set = (on: boolean) => {
    tilt.classList.toggle("on", on)
    tilt.setAttribute("aria-pressed", String(on))
    tilt.setAttribute("aria-label", on ? "Flat map" : "Tilt the map into 3D")
    tilt.textContent = on ? "2D" : "3D"
  }
  tilt.addEventListener("click", () => {
    const on = !engine.tilted
    engine.toggleTilt()
    set(on)
  })
  node.appendChild(tilt)
  // The cinematic world (/3d/): a sibling page, so a plain link.
  const world = document.createElement("a")
  world.className = "hud-btn atlas-world"
  world.href = FLY_HREF
  world.title = "Open this view in the 3D world"
  world.setAttribute("aria-label", "Open this view in the 3D world")
  // The 3D world opens where the map looks; until the map has moved, over Vice City at golden hour.
  let moved = Boolean(OPEN_AT)
  const aim = () => {
    if (moved) world.href = worldHref(engine.view, node.clientHeight || globalThis.innerHeight)
  }
  engine.on("moveEnd", () => {
    moved = true
    aim()
  })
  world.addEventListener("click", aim)
  const glyph = document.createElement("i")
  glyph.className = "ico"
  glyph.setAttribute("style", iconMask("fly"))
  world.appendChild(glyph)
  node.appendChild(world)
  // Two-finger tilts flip it too.
  node.addEventListener("pointerup", () => setTimeout(() => set(engine.tilted), 0))
  // Turned away from north, a compass shows; tap it to face north again.
  const compass = document.createElement("button")
  compass.type = "button"
  compass.className = "hud-btn atlas-compass"
  compass.setAttribute("aria-label", "Face north")
  compass.appendChild(document.createElement("i"))
  compass.addEventListener("click", () => engine.resetNorth())
  node.appendChild(compass)
  let shown = false
  engine.on("cameraChanged", (view) => {
    const turned = Math.abs(view.bearing) > 0.01
    if (turned !== shown) compass.classList.toggle("shown", (shown = turned))
    if (turned) compass.style.setProperty("--bearing", `${-view.bearing}rad`)
    if (view.pitch > 0.05 !== engine.tilted) set(engine.tilted)
  })
  return { syncTilt: () => set(engine.tilted) }
}

/**
 * The map on the element, drawn by our own WebGL engine (src/web/engine):
 * the island, every place by tier, highlighted results, the player's position
 * and a route, tiltable into 3D. Hover shows a tooltip; taps come back as events.
 */
export const AttachMap = Mount.makeStream(
  "AttachMap",
  {
    args: {
      layers: Schema.Array(MapLayer),
      markers: Schema.Array(Marker),
      /** Fade the place layers so results stand out. */
      dim: Schema.Boolean,
      focus: Schema.NullOr(Point),
      me: Schema.NullOr(Point),
      route: Schema.Array(Schema.Tuple([Schema.Finite, Schema.Finite])),
      /** Ids of collectibles marked found, drawn faint. */
      found: Schema.Array(Schema.String),
      /** The opened place, ringed on the map. */
      selected: Schema.NullOr(Schema.String)
    }
  },
  (node: HTMLElement, initial, changes) =>
    Stream.callback<MapEvent>(Effect.fnUntraced(function*(queue) {
      node.classList.add("map-wait")
      // Follow the app from the start; what arrives before the engine is up is applied when it is.
      let latest = initial
      let onChange: ((args: typeof initial) => void) | undefined
      yield* Stream.runForEach(changes, (args) =>
        Effect.sync(() => {
          latest = args
          onChange?.(args)
        })).pipe(Effect.forkScoped)
      // The island in the page is the first view; the engine (a WebGL context and its
      // shaders, a long task on a slow phone) starts once the page has painted and gone idle,
      // so the search is ready to type into first.
      yield* Effect.promise(() => new Promise<void>((resolve) => whenIdle(resolve, 1200)))
      if (getComputedStyle(node).position === "static") node.style.position = "relative"
      node.style.overflow = "hidden"
      let tip: ReturnType<typeof makeTip> | undefined
      let sync: (() => void) | undefined
      let me: { readonly x: number; readonly y: number } | null = latest.me
      const engine: MapEngine = yield* Effect.acquireRelease(
        Effect.sync(() =>
          new MapEngine(node, {
            lo: `/world/${world.lo.file}`,
            hi: `/world/${world.hi.file}`,
            ids: `/world/${world.ids.file}`,
            style: mapStyle(themeById(currentThemeId())),
            // The centre stays over the island (and a little sea); past it, the map rubber-bands back.
            bounds: { minX: SHELL_BOUNDS.minX - 600, minY: SHELL_BOUNDS.minY - 600, maxX: SHELL_BOUNDS.maxX + 600, maxY: SHELL_BOUNDS.maxY + 600 },
            padding,
            glyphs: (categories, stroke) => glyphAtlas(categories, stroke, 128),
            onFirstFrame: () => {
              performance.mark("map-idle")
              revealMap(node)
            },
            onMoveStart: (byUser) => {
              if (byUser) revealMap(node)
              tip?.hide()
            },
            onHover: (hit, x, y) => (hit ? tip?.show(hit, x, y) : tip?.hide()),
            // Hold a finger on a place: its name, kind and distance, without leaving the map.
            onLongPress: (hit, x, y) => {
              buzz(HAPTIC.press)
              const away = me ? Math.hypot(hit.x - me.x, hit.y - me.y) : null
              const note = away === null ? "Tap to open" : `${away < 1000 ? `${Math.round(away)} m` : `${(away / 1000).toFixed(1)} km`} away, tap to open`
              tip?.show(hit, x, y - 12, 2800, note)
            },
            onTap: (hit, at, touch) => {
              sync?.()
              if (!hit) {
                tip?.hide()
                Queue.offerUnsafe(queue, { _tag: "ClickedMap", x: Math.round(at.x), y: Math.round(at.y) })
                return
              }
              if (touch) {
                const p = engine.camera.project(hit.x - world.origin.x, hit.y - world.origin.y)
                if (p) tip?.show(hit, p[0], p[1] - 8, 1600)
              }
              void engine.idOf(hit).then((id) => {
                if (id) Queue.offerUnsafe(queue, { _tag: "ClickedPlace", id, x: Math.round(hit.x), y: Math.round(hit.y) })
              })
            }
          })
        ),
        (engine) => Effect.sync(() => engine.destroy())
      )
      // Reachable from the console and from browser tests.
      ;(globalThis as { __atlasMap?: MapEngine }).__atlasMap = engine
      // A theme picked in the sheet: the same map, in its colours, with no reload.
      const unwatchTheme = onThemeChange((theme) => engine.setStyle(mapStyle(theme)))
      yield* Effect.addFinalizer(() => Effect.sync(unwatchTheme))
      tip = makeTip(node)
      sync = controls(node, engine).syncTilt
      engine.jumpToBounds(SHELL_BOUNDS, padding())
      if (OPEN_AT) openAt(engine, OPEN_AT, node)
      const blockHud = () => engine.overlay.block(hudBoxes(node))
      blockHud()
      const hudWatch = new ResizeObserver(blockHud)
      hudWatch.observe(node)
      const hudTimer = setInterval(blockHud, 1000)
      yield* Effect.addFinalizer(() => Effect.sync(() => {
        hudWatch.disconnect()
        clearInterval(hudTimer)
      }))
      setTimeout(() => revealMap(node), 6000)

      const apply = (args: typeof initial, previous: typeof initial | undefined) => {
        me = args.me
        if (!previous || previous.layers !== args.layers) {
          const on = args.layers.filter((l) => l.visible).map((l) => l.id)
          engine.setLayers(args.layers.length === 0 ? null : on)
          engine.setEarly(narrowed(args.layers) ? on : [])
        }
        if (!previous || previous.dim !== args.dim) engine.setDim(args.dim)
        if (!previous || previous.found !== args.found) engine.setFound(args.found)
        if (!previous || previous.markers !== args.markers) engine.setMarkers(args.markers)
        if (!previous || previous.me !== args.me) engine.setMe(args.me)
        if (!previous || previous.route !== args.route) engine.setRoute(args.route)
        if (!previous || previous.selected !== args.selected) engine.setSelected(args.selected)
        const moved = args.focus && (!previous?.focus || previous.focus.x !== args.focus.x || previous.focus.y !== args.focus.y)
        if (moved && args.focus) {
          revealMap(node)
          engine.flyTo(args.focus, Math.max(engine.camera.zoom, 15), focusPadding())
        } else if (args.markers.length > 0 && JSON.stringify(args.markers.map((m) => m.id)) !== JSON.stringify(previous?.markers.map((m) => m.id))) {
          revealMap(node)
          engine.fitPoints([...args.markers, ...(args.me ? [args.me] : [])], focusPadding(), 15, 700)
        }
        if (args.route.length > 1 && previous?.route !== args.route && previous?.route.length !== args.route.length) {
          engine.fitPoints(args.route.map(([x, y]) => ({ x, y })), sheetPadding(false), 16.5, 700)
        }
      }

      let current = latest
      yield* Effect.tryPromise(() => engine.load()).pipe(Effect.ignore, Effect.forkScoped)
      apply(current, undefined)
      onChange = (args) => {
        const previous = current
        current = args
        apply(args, previous)
      }
    }))
)
