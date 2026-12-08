/**
 * The world app: an Effect UI component that owns the camera view (orbit or
 * drone), the time of day, search, the place card, the label filter and the
 * controls help, and draws the effect-three scene (the streaming world, lent
 * to effect-three's store) under a HUD in the theme's tokens.
 */
import * as EffectThreeUi from "@opsydyn/effect-three-foldkit"
import { borrowed, renderSettings, scene } from "@opsydyn/effect-three"
import { Effect, Schema, Stream } from "effect"
import { Command, Component, Mount, Subscription, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import { Damping, downtown, droneMove, eye, fling, flyTo, fly, fromHash, look, MapView, north, overview, pan, rotate, tilt, toCamera, toDrone, toHash, toOrbit, zoomAt } from "./camera.ts"
import { WorldControls, type Intent } from "./controls.ts"
import { mapHref } from "./handoff.ts"
import { LABEL_GROUPS, layerColor } from "./labels.ts"
import { info } from "./renderer.ts"
import { heightStatus, heightText } from "./buildingText.ts"
import { toGame, toScene } from "./scene.ts"
import { stage } from "./stage.ts"
import { goldenHour, sunState } from "./sun.ts"

export const GOLDEN = goldenHour()

const Card = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  category: Schema.String,
  color: Schema.String,
  area: Schema.Array(Schema.String),
  description: Schema.NullOr(Schema.String),
  hint: Schema.NullOr(Schema.String),
  x: Schema.Finite,
  y: Schema.Finite,
  z: Schema.NullOr(Schema.Finite),
  confidence: Schema.String,
  sources: Schema.Array(Schema.String)
})
type Card = typeof Card.Type

const Hit = Schema.Struct({ id: Schema.String, name: Schema.String, sub: Schema.String, color: Schema.String, x: Schema.Finite, y: Schema.Finite, z: Schema.NullOr(Schema.Finite) })
type Hit = typeof Hit.Type

const Position = Schema.Struct({ x: Schema.Finite, y: Schema.Finite, z: Schema.optional(Schema.Finite) })

/** What the API returns for a place, as far as the card needs it. */
const Detail = Schema.Struct({
  hit: Schema.Struct({
    place: Schema.Struct({
      id: Schema.String,
      name: Schema.String,
      area: Schema.Array(Schema.String),
      description: Schema.optional(Schema.String),
      hint: Schema.optional(Schema.String),
      position: Position,
      confidence: Schema.String
    }),
    layer: Schema.optional(Schema.String)
  }),
  category: Schema.Struct({ name: Schema.String, tone: Schema.optional(Schema.String), color: Schema.optional(Schema.String) }),
  sources: Schema.Array(Schema.Struct({ name: Schema.String }))
})

const SearchHits = Schema.Struct({
  hits: Schema.Array(
    Schema.Struct({
      place: Schema.Struct({ id: Schema.String, name: Schema.String, area: Schema.Array(Schema.String), position: Position }),
      categoryName: Schema.optional(Schema.String),
      layer: Schema.optional(Schema.String)
    })
  )
})

const Message = UiSchema.TaggedEnum({
  Panned: { fx: Schema.Finite, fz: Schema.Finite, tx: Schema.Finite, tz: Schema.Finite },
  Zoomed: { factor: Schema.Finite, anchor: Schema.NullOr(Schema.Tuple([Schema.Finite, Schema.Finite, Schema.Finite])) },
  Turned: { heading: Schema.Finite, pitch: Schema.Finite },
  Flung: { vx: Schema.Finite, vz: Schema.Finite },
  FlewIn: { x: Schema.Finite, y: Schema.Finite, z: Schema.Finite },
  Tapped: { id: Schema.NullOr(Schema.String) },
  TappedBuilding: { name: Schema.String, height: Schema.Finite, kind: Schema.Finite, x: Schema.Finite, y: Schema.Finite, z: Schema.Finite },
  Flew: { forward: Schema.Finite, right: Schema.Finite, up: Schema.Finite, turn: Schema.Finite, dt: Schema.Finite },
  Looked: { heading: Schema.Finite, pitch: Schema.Finite },
  Droned: { forward: Schema.Finite, right: Schema.Finite, up: Schema.Finite, boost: Schema.Boolean, dt: Schema.Finite },
  Locked: { locked: Schema.Boolean },
  ToggledDrone: {},
  WorldReady: {},
  SetHours: { hours: Schema.Finite },
  TogglePlay: {},
  Ticked: {},
  HashTick: {},
  ReceivedCard: { card: Card },
  FailedCard: { id: Schema.String, reason: Schema.String },
  ClosedCard: {},
  Typed: { query: Schema.String },
  ReceivedHits: { hits: Schema.Array(Hit) },
  PickedHit: { hit: Hit },
  WentTo: { preset: Schema.String },
  ResetNorth: {},
  ToggledStats: {},
  ToggledHelp: {},
  DismissedHint: {},
  ToggledFilters: {},
  ToggledGroup: { id: Schema.String },
  ShowedAllGroups: {},
  Escaped: {},
  SlashPressed: {},
  Lifecycle: { lifecycle: EffectThreeUi.SceneLifecycle }
})
type Message = typeof Message.Type

const fromIntent = (intent: Intent): Message => {
  switch (intent._tag) {
    case "Pan":
      return Message.Panned({ fx: intent.from[0], fz: intent.from[1], tx: intent.to[0], tz: intent.to[1] })
    case "Zoom":
      return Message.Zoomed({ factor: intent.factor, anchor: intent.anchor ? [intent.anchor[0], intent.anchor[1], intent.anchor[2]] : null })
    case "Turn":
      return Message.Turned({ heading: intent.heading, pitch: intent.pitch })
    case "Fling":
      return Message.Flung({ vx: intent.vx, vz: intent.vz })
    case "FlyIn":
      return Message.FlewIn({ x: intent.anchor[0], y: intent.anchor[1], z: intent.anchor[2] })
    case "Tap":
      return Message.Tapped({ id: intent.id })
    case "TapBuilding":
      return Message.TappedBuilding({ name: intent.name, height: intent.height, kind: intent.kind, x: intent.at[0], y: intent.at[1], z: intent.at[2] })
    case "Fly":
      return Message.Flew({ forward: intent.forward, right: intent.right, up: intent.up, turn: intent.turn, dt: intent.dt })
    case "Look":
      return Message.Looked({ heading: intent.heading, pitch: intent.pitch })
    case "Drone":
      return Message.Droned({ forward: intent.forward, right: intent.right, up: intent.up, boost: intent.boost, dt: intent.dt })
    case "Locked":
      return Message.Locked({ locked: intent.locked })
  }
}

const api = (path: string) => fetch(path, { headers: { accept: "application/json" } }).then((r) => {
  if (!r.ok) throw new Error(`HTTP ${r.status}`)
  return r.json() as Promise<unknown>
})

const toneColor = (tone: string | undefined, layer: string | undefined) => (tone ? `var(--tone-${tone})` : layerColor(layer ?? "", "var(--muted)"))

const LoadCard = Command.make("world/LoadCard", { args: { id: Schema.String } }, ({ id }) =>
  Effect.tryPromise(() => api(`/api/v1/places/${encodeURIComponent(id)}`)).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Detail)),
    Effect.map((d) =>
      Message.ReceivedCard({
        card: {
          id: d.hit.place.id,
          name: d.hit.place.name,
          category: d.category.name,
          color: toneColor(d.category.tone, d.hit.layer),
          area: d.hit.place.area,
          description: d.hit.place.description ?? null,
          hint: d.hit.place.hint ?? null,
          x: d.hit.place.position.x,
          y: d.hit.place.position.y,
          z: d.hit.place.position.z ?? null,
          confidence: d.hit.place.confidence,
          sources: d.sources.map((s) => s.name)
        }
      })
    ),
    Effect.catch((e) => Effect.succeed(Message.FailedCard({ id, reason: String(e) })))
  ))

const RunSearch = Command.make("world/Search", { args: { query: Schema.String } }, ({ query }) =>
  Effect.tryPromise(() => api(`/api/v1/search?q=${encodeURIComponent(query)}&limit=6`)).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(SearchHits)),
    Effect.map((r) =>
      Message.ReceivedHits({
        hits: r.hits.map((h) => ({
          id: h.place.id,
          name: h.place.name,
          sub: [h.categoryName, ...h.place.area.slice(0, 1)].filter(Boolean).join(" · "),
          color: layerColor(h.layer ?? "", "var(--muted)"),
          x: h.place.position.x,
          y: h.place.position.y,
          z: h.place.position.z ?? null
        }))
      })
    ),
    Effect.orElseSucceed(() => Message.ReceivedHits({ hits: [] }))
  ))

/** Starts loading the tiles a fly-to will need, so they stream in ahead of the camera. */
const Prefetch = Command.make("world/Prefetch", { args: { view: MapView } }, ({ view }) =>
  Effect.sync(() => {
    stage.world?.prefetch(toCamera(view).position)
    return Message.Ticked()
  }))

/** Mirrors the view in the address bar, so any view can be shared. */
const SyncHash = Command.make("world/SyncHash", { args: { view: MapView, hours: Schema.Finite } }, ({ view, hours }) =>
  Effect.sync(() => {
    const hash = toHash(view, hours)
    if (location.hash !== hash) history.replaceState(null, "", `${location.pathname}${location.search}${hash}`)
    return Message.Ticked()
  }))

/** Lets the mouse go (leaving drone mode). */
const ReleasePointer = Command.make("world/ReleasePointer", {}, () =>
  Effect.sync(() => {
    if (document.pointerLockElement) document.exitPointerLock()
    return Message.Ticked()
  }))

/** Keeps a choice for the next visit; storage can be full or disabled. */
const Store = Command.make("world/Store", { args: { key: Schema.String, value: Schema.String } }, ({ key, value }) =>
  Effect.sync(() => {
    try {
      localStorage.setItem(key, value)
    } catch {
      // The choice holds for this visit.
    }
    return Message.Ticked()
  }))

const FocusSearch = Command.make("world/FocusSearch", {}, () =>
  Effect.sync(() => {
    const el = document.getElementById("world-search")
    if (el instanceof HTMLInputElement) {
      el.focus()
      el.select()
    }
    return Message.Ticked()
  }))

/** Appends the label layer into its host element. */
const AttachLabels = Mount.make("AttachLabels", {}, (node: HTMLElement) =>
  Effect.sync(() => {
    if (stage.labels && stage.labels.element.parentElement !== node) node.appendChild(stage.labels.element)
  }))

const PRESETS: Record<string, { readonly label: string; readonly view: MapView }> = {
  island: { label: "Island", view: overview },
  downtown: { label: "Vice City", view: downtown },
  beach: { label: "Vice Beach", view: { x: 5250, y: 0, z: 1300, distance: 1300, heading: 0.9, pitch: 1.2, damping: Damping.fly } },
  keys: { label: "Keys", view: { x: 1400, y: 0, z: 6800, distance: 3800, heading: -0.3, pitch: 1.05, damping: Damping.fly } },
  kalaga: { label: "Mt Kalaga", view: { x: 0, y: 200, z: -5600, distance: 5200, heading: 2.6, pitch: 1.1, damping: Damping.fly } }
}

const HINT_KEY = "leonida-atlas:3d-hint"
const LABELS_KEY = "leonida-atlas:3d-labels"

const stored = (key: string) => {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

const storedHidden = (): ReadonlyArray<string> => {
  try {
    const raw: unknown = JSON.parse(stored(LABELS_KEY) ?? "[]")
    return Array.isArray(raw) ? raw.filter((id): id is string => typeof id === "string" && LABEL_GROUPS.some((g) => g.id === id)) : []
  } catch {
    return []
  }
}

const media = (query: string) => typeof matchMedia === "function" && matchMedia(query).matches
/** Touch-first devices get the touch controls in the help, and the stick in drone mode. */
const COARSE = media("(pointer: coarse)")
/** With reduced motion, fly-tos cut instead of gliding. */
const REDUCED = media("(prefers-reduced-motion: reduce)")

const environment = EffectThreeUi.makeEnvironment(window, {
  renderer: (canvas) => stage.rendererFor(canvas),
  pixelRatio: [1, Math.min(2, window.devicePixelRatio || 1)]
})
const sceneMount = EffectThreeUi.makeSceneMount(environment)
export const lend = (world: import("three").Object3D) => environment.store.lend("world", world)

const initial = (() => {
  const fromUrl = fromHash(location.hash)
  return fromUrl ?? { view: overview, hours: GOLDEN }
})()

const groundAt = (x: number, z: number) => stage.world?.groundAt(x, z) ?? 0

/** The view that frames a place's card: closer in, centred on the place. */
const framing = (view: MapView, card: Card): MapView => {
  const [x, , z] = toScene(card.x, card.y, 0)
  const y = card.z ?? groundAt(x, z)
  return flyTo(view, [x, y, z], { distance: Math.min(Math.max(180, view.distance * 0.7), 900) })
}

/** The orbit view to share or hand to the 2D map: in drone mode, the ground under the eye seen from its height. */
const shareable = (view: MapView, drone: boolean): MapView => {
  if (!drone) return view
  const [x, y, z] = eye(view)
  return { ...view, x, y: 0, z, distance: Math.max(60, (y - groundAt(x, z)) * 1.5), pitch: Math.min(view.pitch, 1.2) }
}

const aria = (on: boolean) => (on ? "true" : "false")

const clock = (hours: number) => {
  const h = Math.floor(hours)
  const m = Math.floor((hours - h) * 60)
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`
}

/** The controls, for the help overlay: what to press, what it does. */
const HELP: ReadonlyArray<{ readonly title: string; readonly rows: ReadonlyArray<readonly [string, string]> }> = [
  {
    title: "Mouse",
    rows: [["Drag", "Move"], ["Scroll or pinch", "Zoom at the cursor"], ["Right-drag or Shift-drag", "Turn and tilt"], ["Double-click", "Fly in"], ["Click a label", "Open the place"]]
  },
  {
    title: "Touch",
    rows: [["Drag", "Move"], ["Pinch", "Zoom"], ["Twist", "Turn"], ["Two fingers up or down", "Tilt"], ["Double-tap", "Fly in"]]
  },
  {
    title: "Keyboard",
    rows: [["W A S D or arrows", "Move"], ["Q / E", "Turn"], ["R / F or + / −", "Zoom"], ["Shift", "Faster"], ["N", "Face north"], ["Home", "Whole island"], ["/", "Search"], ["?", "This help"]]
  },
  {
    title: "Drone (V)",
    rows: [["Click the view", "Steer with the mouse"], ["W A S D", "Fly where you look"], ["Space or E / C or Q", "Up / down"], ["Shift", "Boost"], ["Esc", "Release the mouse"], ["Touch", "Drag to look, stick to fly, two fingers to climb"], ["V", "Back to orbit"]]
  }
]

const Model = Schema.Struct({
  view: MapView,
  hours: Schema.Finite,
  playing: Schema.Boolean,
  ready: Schema.Boolean,
  card: Schema.NullOr(Card),
  cardLoading: Schema.Boolean,
  error: Schema.NullOr(Schema.String),
  query: Schema.String,
  hits: Schema.Array(Hit),
  stats: Schema.Boolean,
  deepLinked: Schema.Boolean,
  /** Drone mode: free flight instead of the orbit. */
  drone: Schema.Boolean,
  /** The mouse is captured for drone mouse-look. */
  locked: Schema.Boolean,
  /** The controls help is open. */
  help: Schema.Boolean,
  /** The first-visit hint shows (until dismissed, remembered). */
  hint: Schema.Boolean,
  /** The label filter is open. */
  filters: Schema.Boolean,
  /** Label groups hidden by the filter (LABEL_GROUPS ids), remembered. */
  hidden: Schema.Array(Schema.String)
})
type Model = typeof Model.Type
type H = Html.H<Message>

/** Top left: the wordmark, the search with its hits, and the places to fly to. */
const searchPanel = (h: H, model: Model) =>
  h.header.class("panel top").children(
    h.a.class("wordmark").attr("href", "/").children(h.span.class("mark").children(""), h.span.children("Leonida Atlas"), h.em.children("World")),
    h.div.class("search").children(
      h.input
        .attr("id", "world-search")
        .attr("type", "search")
        .attr("placeholder", "Search Leonida")
        .attr("aria-label", "Search places")
        .attr("autocomplete", "off")
        .attr("enterkeyhint", "go")
        .attr("value", model.query)
        .on("input", ({ value }) => Message.Typed({ query: value }))
        .on("keydown", ({ key }) => (key === "Enter" && model.hits[0] ? Message.PickedHit({ hit: model.hits[0] }) : undefined)),
      model.hits.length > 0 &&
        h.ul.class("hits").attr("role", "listbox").children(
          model.hits.map((hit) =>
            h.li.key(hit.id).children(
              h.button.attr("type", "button").attr("style", `--c:${hit.color}`).on("click", Message.PickedHit({ hit })).children(h.b.children(hit.name), h.small.children(hit.sub))
            )
          )
        )
    ),
    h.nav.class("presets").attr("aria-label", "Places to fly to").children(
      ...Object.entries(PRESETS).map(([id, p]) => h.button.attr("type", "button").on("click", Message.WentTo({ preset: id })).children(p.label))
    )
  )

/** A square HUD button that is on or off. */
const toggleButton = (h: H, on: boolean) => h.button.class(on ? "hud-btn on" : "hud-btn").attr("type", "button")

/** Top right: the 2D map, drone, labels, compass and help. */
const toolbar = (h: H, model: Model) => {
  const mapLink = mapHref(shareable(model.view, model.drone), typeof innerHeight === "number" ? innerHeight : 900)
  const filtered = !model.filters && model.hidden.length > 0
  return h.div.class("tools").attr("role", "toolbar").attr("aria-label", "View").children(
    h.a.class("hud-btn").attr("href", mapLink).attr("title", "Open this view on the 2D map").attr("aria-label", "Open this view on the 2D map").children("2D"),
    toggleButton(h, model.drone)
      .attr("aria-pressed", aria(model.drone))
      .attr("title", model.drone ? "Back to orbit (V)" : "Drone: fly freely (V)")
      .attr("aria-label", "Drone mode")
      .on("click", Message.ToggledDrone())
      .children(h.i.class("ico ico-drone").children("")),
    h.button
      .class(filtered ? "hud-btn dot" : model.filters ? "hud-btn on" : "hud-btn")
      .attr("type", "button")
      .attr("aria-expanded", aria(model.filters))
      .attr("aria-controls", "world-filters")
      .attr("title", "Labels")
      .attr("aria-label", "Choose which labels show")
      .on("click", Message.ToggledFilters())
      .children(h.i.class("ico ico-labels").children("")),
    h.button
      .class("hud-btn compass")
      .attr("type", "button")
      .attr("title", "Face north (N)")
      .attr("aria-label", "Face north")
      .on("click", Message.ResetNorth())
      .children(h.i.attr("style", `transform: rotate(${model.view.heading.toFixed(3)}rad)`).children("")),
    toggleButton(h, model.help)
      .attr("aria-expanded", aria(model.help))
      .attr("title", "Controls (?)")
      .attr("aria-label", "Controls help")
      .on("click", Message.ToggledHelp())
      .children("?")
  )
}

/** The label filter: one switch per group of layers, remembered. */
const filterPanel = (h: H, model: Model) =>
  h.section.class("panel filters").attr("id", "world-filters").attr("aria-label", "Labels").children(
    h.header.children(
      h.h2.children("Labels"),
      model.hidden.length > 0 && h.button.class("link").attr("type", "button").on("click", Message.ShowedAllGroups()).children("Show all")
    ),
    h.ul.children(
      LABEL_GROUPS.map((g) => {
        const on = !model.hidden.includes(g.id)
        return h.li.key(g.id).children(
          h.button
            .class(on ? "toggle on" : "toggle")
            .attr("type", "button")
            .attr("role", "switch")
            .attr("aria-checked", aria(on))
            .attr("style", `--c:var(--tone-${g.tone})`)
            .on("click", Message.ToggledGroup({ id: g.id }))
            .children(h.i.children(""), h.span.children(g.name))
        )
      })
    )
  )

const dayPartOf = (hours: number) => {
  const sun = sunState(hours)
  if (sun.night > 0.6) return "Night"
  if (sun.golden > 0.3) return "Golden hour"
  return sun.elevation > 0 ? "Day" : "Dusk"
}

/** The time of day: play, the clock and slider, and four moments. */
const timeBar = (h: H, model: Model) => {
  const dayPart = dayPartOf(model.hours)
  return h.div.class("time").children(
    h.button
      .class("play")
      .attr("type", "button")
      .attr("aria-label", model.playing ? "Pause the day" : "Play the day")
      .on("click", Message.TogglePlay())
      .children(h.i.class(model.playing ? "ico ico-pause" : "ico ico-play").children("")),
    h.label.children(
      h.span.class("clock").children(clock(model.hours), h.small.children(dayPart)),
      h.input
        .attr("type", "range")
        .attr("min", "0")
        .attr("max", "24")
        .attr("step", "0.05")
        .attr("value", String(model.hours))
        .attr("aria-label", "Time of day")
        .attr("aria-valuetext", `${clock(model.hours)}, ${dayPart}`)
        .on("input", ({ value }) => Message.SetHours({ hours: Number(value) }))
    ),
    h.div.class("chips").children(
      ...([[6.2, "Dawn"], [12.5, "Noon"], [GOLDEN, "Golden"], [21.5, "Night"]] as const).map(([hours, label]) =>
        h.button.attr("type", "button").attr("aria-pressed", aria(Math.abs(model.hours - hours) < 0.05)).on("click", Message.SetHours({ hours })).children(label)
      )
    )
  )
}

const droneTip = (locked: boolean) => {
  if (COARSE) return "Drag to look · stick to fly · two fingers up or down to climb · V or the drone button to land"
  return locked
    ? "W A S D fly · Space / C up and down · Shift boost · Esc releases the mouse"
    : "Click the view to steer with the mouse · W A S D fly · Space / C up and down · V to land"
}

/** First visit: how to move, until dismissed. */
const hintPanel = (h: H) =>
  h.aside.class("panel hint").attr("aria-label", "How to explore").children(
    h.p.children(
      COARSE
        ? "Drag to move, pinch to zoom, twist with two fingers to turn. Tap a label to open it."
        : "Drag to move, scroll to zoom, right-drag to turn and tilt. Press V to fly a drone."
    ),
    h.div.class("row").children(
      h.button.class("btn").attr("type", "button").on("click", Message.ToggledHelp()).children("All controls"),
      h.button.class("btn primary").attr("type", "button").on("click", Message.DismissedHint()).children("Got it")
    )
  )

/** A card for a building tapped in the world: its footprint traced from the game map, its height and how it is known. */
const buildingCard = (tap: { name: string; height: number; kind: number; x: number; y: number; z: number }): Card => {
  const [x, y] = toGame(tap.x, tap.z)
  return {
    id: "",
    name: tap.name || "Building",
    category: "Building",
    color: "var(--text-2)",
    area: [],
    description: heightText(tap.height, tap.kind),
    hint: "Footprint traced from the game map.",
    x,
    y,
    z: null,
    confidence: heightStatus(tap.kind),
    sources: []
  }
}

const cardMeta = (card: Card) => {
  const z = card.z !== null ? `, ${card.z.toFixed(0)} m` : ""
  const sources = card.sources.length > 0 ? ` · ${card.sources.join(", ")}` : ""
  return `${card.x.toFixed(0)}, ${card.y.toFixed(0)}${z} · ${card.confidence}${sources}`
}

/** The open place: a panel on wide screens, a bottom sheet on phones. */
const cardPanel = (h: H, card: Card) =>
  h.article.class("panel card").attr("style", `--c:${card.color}`).attr("aria-label", card.name).children(
    h.button.class("close").attr("type", "button").attr("aria-label", "Close").on("click", Message.ClosedCard()).children(h.i.class("ico ico-close").children("")),
    h.p.class("kind").children(card.category),
    h.h2.children(card.name),
    card.area.length > 0 && h.p.class("area").children(card.area.join(" · ")),
    card.description && h.p.class("desc").children(card.description),
    card.hint && h.p.class("hint-text").children(card.hint),
    h.p.class("meta").children(cardMeta(card)),
    h.a
      .class("btn primary")
      .attr("href", card.id ? `/?place=${encodeURIComponent(card.id)}` : `/?at=${Math.round(card.x)},${Math.round(card.y)},16.00,0.000,0.000`)
      .children("Open on the map")
  )

/** The controls help: touch first on touch screens. */
const helpPanel = (h: H) =>
  h.section.class("panel help").attr("role", "dialog").attr("aria-modal", "true").attr("aria-labelledby", "world-help-title").children(
    h.header.children(
      h.h2.attr("id", "world-help-title").children("Controls"),
      h.button.class("close").attr("type", "button").attr("aria-label", "Close").on("click", Message.ToggledHelp()).children(h.i.class("ico ico-close").children(""))
    ),
    h.div.class("help-grid").children(
      ...(COARSE ? [HELP[1]!, HELP[3]!, HELP[0]!, HELP[2]!] : HELP).map((section) =>
        h.div.class("help-section").children(
          h.h3.children(section.title),
          h.dl.children(...section.rows.flatMap(([keys, what]) => [h.dt.children(keys), h.dd.children(what)]))
        )
      )
    ),
    h.p.class("disclaimer-inline").children(
      "An artistic reconstruction from the Leonida Atlas open data, not game footage. Buildings are drawn only where the game map draws one. Heights come from rooftops measured in game (gtamaplib) or the real building each is modelled on (gtadb; © OpenStreetMap contributors, ODbL); a building of unknown height stands one storey. Windows are drawn, not recorded."
    )
  )

const statsText = () =>
  `${info.backend} · ${info.fps.toFixed(0)} fps · ${info.calls} calls · ${(info.triangles / 1000).toFixed(0)}k tris\n` +
  `tiles ${stage.world?.stats.drawn ?? 0}/${stage.world?.stats.ready ?? 0} · pending ${stage.world?.stats.pending ?? 0} · ${((stage.world?.stats.bytes ?? 0) / 1e6).toFixed(2)} MB`

const gesturesClass = (model: Model) => {
  if (!model.drone) return "gestures"
  return model.locked ? "gestures drone locked" : "gestures drone"
}

const GESTURES_LABEL = {
  orbit: "3D world. Drag to move, scroll or pinch to zoom, right-drag or two fingers to turn and tilt, double-tap to fly in. Press question mark for all controls.",
  drone: "3D world, drone mode. Click to steer with the mouse, W A S D to fly, Space and C to climb and descend, V to return to orbit."
} as const

/** What opens over the world: the filter, the first-visit hint, the place card and the help. */
const panels = (h: H, model: Model) => [
  model.filters && filterPanel(h, model),
  model.hint && !model.drone && hintPanel(h),
  model.card && cardPanel(h, model.card),
  model.help && h.div.class("scrim").on("click", Message.ToggledHelp()).children(""),
  model.help && helpPanel(h)
]

/** What the world says about itself: drone hints, loading, errors, the boot veil and the frame stats. */
const status = (h: H, model: Model) => [
  model.drone && h.p.class("drone-tip").attr("role", "status").children(droneTip(model.locked)),
  model.cardLoading && h.p.class("toast").attr("role", "status").children("Loading place…"),
  model.error && h.p.class("toast error").attr("role", "alert").children(model.error),
  !model.ready && h.div.class("veil").children(h.p.children("Building Leonida…")),
  model.stats && h.pre.class("stats").children(statsText())
]

/** The camera to render: with reduced motion, a fly-to cuts (effect-three shows a camera without damping at once). */
const rendered = (view: MapView): MapView => (REDUCED && view.damping <= Damping.fly ? { ...view, damping: 0 } : view)

export const WorldApp = Html.component({
  name: "WorldApp",
  model: Model,
  message: Message
}).make({
  init: ($) =>
    $.set({
      view: initial.view,
      hours: initial.hours,
      playing: false,
      ready: false,
      card: null,
      cardLoading: false,
      error: null,
      query: "",
      hits: [],
      stats: new URLSearchParams(location.search).has("stats"),
      deepLinked: location.hash.length > 1,
      drone: false,
      locked: false,
      help: false,
      hint: stored(HINT_KEY) === null,
      filters: false,
      hidden: storedHidden()
    }),
  update: {
    Panned: ($, { fx, fz, tx, tz }) => $.evolve({ view: (v) => pan(v, [fx, fz], [tx, tz]) }),
    Zoomed: ($, { factor, anchor }) => $.evolve({ view: (v) => zoomAt(v, factor, anchor ?? undefined) }),
    Turned: ($, { heading, pitch }) => $.evolve({ view: (v) => tilt(rotate(v, heading), pitch) }),
    Flung: ($, { vx, vz }) => $.evolve({ view: (v) => fling(v, [vx, vz]) }),
    FlewIn: ($, { x, y, z }) => {
      const view = flyTo($.model.view, [x, y, z], { distance: Math.max(60, $.model.view.distance * 0.3) })
      return $.evolve({ view: () => view }).run(Prefetch.make({ view }))
    },
    Flew: ($, input) => ($.model.drone ? $.model : $.evolve({ view: (v) => fly(v, input, input.dt) })),
    Looked: ($, { heading, pitch }) => ($.model.drone ? $.evolve({ view: (v) => look(v, heading, pitch) }) : $.model),
    Droned: ($, input) => ($.model.drone ? $.evolve({ view: (v) => droneMove(v, input, input.dt, groundAt) }) : $.model),
    Locked: ($, { locked }) => $.evolve({ locked: () => locked }),
    ToggledDrone: ($) => {
      if ($.model.drone) {
        const view = toOrbit($.model.view, groundAt)
        return $.evolve({ drone: () => false, view: () => view, locked: () => false }).run(ReleasePointer.make({}))
      }
      return $.evolve({ drone: () => true, view: (v) => toDrone(v), hint: () => false, help: () => false, filters: () => false })
    },
    Tapped: ($, { id }) => {
      if (stage.labels) stage.labels.selected = id
      // Empty ground closes the card and the filter.
      if (!id) return $.model.card || $.model.filters ? $.evolve({ card: () => null, filters: () => false }) : $.model
      return $.evolve({ cardLoading: () => true }).run(LoadCard.make({ id }))
    },
    TappedBuilding: ($, tap) => {
      if (stage.labels) stage.labels.selected = null
      return $.evolve({ card: () => buildingCard(tap), filters: () => false })
    },
    WorldReady: ($) => {
      if ($.model.ready) return $.model
      // The opening shot: from the whole island down into Vice City.
      const view = $.model.deepLinked ? $.model.view : downtown
      return $.evolve({ ready: () => true, view: () => view }).run(Prefetch.make({ view }))
    },
    SetHours: ($, { hours }) => $.evolve({ hours: () => ((hours % 24) + 24) % 24 }),
    TogglePlay: ($) => $.evolve({ playing: (p) => !p }),
    Ticked: ($) => ($.model.playing ? $.evolve({ hours: (h) => (h + 0.025) % 24 }) : $.model),
    HashTick: ($) => ($.model.ready ? $.run(SyncHash.make({ view: shareable($.model.view, $.model.drone), hours: $.model.hours })) : $.model),
    ReceivedCard: ($, { card }) => {
      // A place opens in orbit, framed.
      const view = framing($.model.drone ? toOrbit($.model.view, groundAt) : $.model.view, card)
      const next = $.evolve({ card: () => card, cardLoading: () => false, view: () => view, drone: () => false, filters: () => false, hint: () => false }).run(Prefetch.make({ view }))
      return $.model.drone ? next.run(ReleasePointer.make({})) : next
    },
    FailedCard: ($, { id, reason }) => {
      // Offline or the API is down: the card still opens from the place's own world data.
      const local = stage.labels?.find(id)
      if (!local) return $.evolve({ cardLoading: () => false, error: () => "That place could not be loaded. Check the connection and try again." })
      const [x, y] = toGame(local.position.x, local.position.z)
      const card: Card = {
        id, name: local.name, category: local.sub, color: local.color, area: [], description: null,
        hint: null, x, y, z: local.position.y, confidence: "offline", sources: []
      }
      console.warn("world: place details unavailable", reason)
      const view = framing($.model.drone ? toOrbit($.model.view, groundAt) : $.model.view, card)
      const next = $.evolve({ card: () => card, cardLoading: () => false, view: () => view, drone: () => false, filters: () => false, hint: () => false }).run(Prefetch.make({ view }))
      return $.model.drone ? next.run(ReleasePointer.make({})) : next
    },
    ClosedCard: ($) => {
      if (stage.labels) stage.labels.selected = null
      return $.evolve({ card: () => null })
    },
    Typed: ($, { query }) => {
      const next = $.evolve({ query: () => query })
      return query.trim().length >= 2 ? next.run(RunSearch.make({ query })) : $.evolve({ query: () => query, hits: () => [] })
    },
    ReceivedHits: ($, { hits }) => $.evolve({ hits: () => ($.model.query.trim().length >= 2 ? hits : []) }),
    PickedHit: ($, { hit }) => {
      if (stage.labels) stage.labels.selected = hit.id
      return $.evolve({ hits: () => [], query: () => hit.name, cardLoading: () => true }).run(LoadCard.make({ id: hit.id }))
    },
    WentTo: ($, { preset }) => {
      const p = PRESETS[preset]
      if (!p) return $.model
      if (stage.labels) stage.labels.selected = null
      const next = $.evolve({ view: () => p.view, card: () => null, drone: () => false }).run(Prefetch.make({ view: p.view }))
      return $.model.drone ? next.run(ReleasePointer.make({})) : next
    },
    ResetNorth: ($) => ($.model.drone ? $.evolve({ view: (v) => look(v, -v.heading, 0) }) : $.evolve({ view: north })),
    ToggledStats: ($) => $.evolve({ stats: (s) => !s }),
    ToggledHelp: ($) => {
      const next = $.evolve({ help: (h) => !h, hint: () => false, filters: () => false })
      return $.model.hint ? next.run(Store.make({ key: HINT_KEY, value: "seen" })) : next
    },
    DismissedHint: ($) => $.evolve({ hint: () => false }).run(Store.make({ key: HINT_KEY, value: "seen" })),
    ToggledFilters: ($) => $.evolve({ filters: (f) => !f, help: () => false }),
    ToggledGroup: ($, { id }) => {
      const hidden = $.model.hidden.includes(id) ? $.model.hidden.filter((h) => h !== id) : [...$.model.hidden, id]
      return $.evolve({ hidden: () => hidden }).run(Store.make({ key: LABELS_KEY, value: JSON.stringify(hidden) }))
    },
    ShowedAllGroups: ($) => $.evolve({ hidden: () => [] }).run(Store.make({ key: LABELS_KEY, value: "[]" })),
    Escaped: ($) => {
      if ($.model.help) return $.evolve({ help: () => false })
      if ($.model.filters) return $.evolve({ filters: () => false })
      if ($.model.hits.length > 0) return $.evolve({ hits: () => [] })
      if ($.model.card) {
        if (stage.labels) stage.labels.selected = null
        return $.evolve({ card: () => null })
      }
      if ($.model.drone) return $.evolve({ drone: () => false, view: (v) => toOrbit(v, groundAt), locked: () => false })
      return $.model
    },
    SlashPressed: ($) => $.run(FocusSearch.make({})),
    Lifecycle: ($, { lifecycle }) => (lifecycle._tag === "FailedScene" ? $.evolve({ error: () => lifecycle.reason }) : $.model)
  },
  view: (h, model) => {
    const sun = sunState(model.hours)
    stage.hours = model.hours
    stage.drone = model.drone
    stage.labels?.setHidden(model.hidden)
    return h.div.class(model.drone ? "world drone" : "world").children(
      EffectThreeUi.view(
        {
          scene: scene({
            camera: toCamera(rendered(model.view)),
            children: [borrowed({ key: "world", id: "world" })],
            render: renderSettings({ frames: "always", toneMapping: "aces", exposure: sun.exposure })
          }),
          mount: sceneMount,
          className: "stage",
          onLifecycle: (lifecycle) => Message.Lifecycle({ lifecycle })
        },
        h
      ),
      h.div.class("labels-host").onMount(AttachLabels().pipe(Mount.map(() => Component.noop))),
      h.div
        .class(gesturesClass(model))
        .attr("aria-label", model.drone ? GESTURES_LABEL.drone : GESTURES_LABEL.orbit)
        .onMount(WorldControls().pipe(Mount.map(fromIntent))),
      searchPanel(h, model),
      toolbar(h, model),
      timeBar(h, model),
      !model.hint && h.p.class("disclaimer").children("Artistic reconstruction from open data · not game footage · heights © OpenStreetMap contributors"),
      ...panels(h, model),
      ...status(h, model)
    )
  },
  subscriptions: ($) => [
    $.model.playing && Subscription.make("day", Stream.tick("50 millis").pipe(Stream.map(() => Message.Ticked()))),
    $.model.stats && Subscription.make("stats", Stream.tick("500 millis").pipe(Stream.map(() => Message.Ticked()))),
    !$.model.ready && Subscription.make("ready", Stream.tick("100 millis").pipe(Stream.filter(() => stage.ready), Stream.map(() => Message.WorldReady()))),
    // The address bar follows the view, so any view can be shared or reloaded.
    $.model.ready && Subscription.make("hash", Stream.tick("1 second").pipe(Stream.map(() => Message.HashTick()))),
    HtmlSubscription.keySequences([
      { key: "Escape", message: Message.Escaped(), whileTyping: true },
      { key: "`", message: Message.ToggledStats() },
      { key: "?", message: Message.ToggledHelp() },
      { key: "v", message: Message.ToggledDrone() },
      { key: "n", message: Message.ResetNorth() },
      { key: "Home", message: Message.WentTo({ preset: "island" }) },
      { key: "/", message: Message.SlashPressed() }
    ])
  ]
})
