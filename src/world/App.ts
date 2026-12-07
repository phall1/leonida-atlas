/**
 * The world app: an Effect UI component that owns the camera view, the time
 * of day, search and the place card, and draws the effect-three scene (the
 * streaming world, lent to effect-three's store) under a HUD.
 */
import * as EffectThreeUi from "@opsydyn/effect-three-foldkit"
import { borrowed, renderSettings, scene } from "@opsydyn/effect-three"
import { Effect, Schema, Stream } from "effect"
import { Command, Component, Mount, Subscription, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import { Damping, downtown, flyTo, fling, fromHash, limit, MapView, overview, pan, rotate, tilt, toCamera, toHash, zoomAt } from "./camera.ts"
import { WorldControls, type Intent } from "./controls.ts"
import { info } from "./renderer.ts"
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

/** What the API returns for a place, as far as the card needs it. */
const Detail = Schema.Struct({
  hit: Schema.Struct({
    place: Schema.Struct({
      id: Schema.String,
      name: Schema.String,
      area: Schema.Array(Schema.String),
      description: Schema.optional(Schema.String),
      hint: Schema.optional(Schema.String),
      position: Schema.Struct({ x: Schema.Finite, y: Schema.Finite, z: Schema.optional(Schema.Finite) }),
      confidence: Schema.String
    }),
    color: Schema.optional(Schema.String)
  }),
  category: Schema.Struct({ name: Schema.String, color: Schema.optional(Schema.String) }),
  sources: Schema.Array(Schema.Struct({ name: Schema.String }))
})

const SearchHits = Schema.Struct({
  hits: Schema.Array(
    Schema.Struct({
      place: Schema.Struct({
        id: Schema.String,
        name: Schema.String,
        area: Schema.Array(Schema.String),
        position: Schema.Struct({ x: Schema.Finite, y: Schema.Finite, z: Schema.optional(Schema.Finite) })
      }),
      color: Schema.optional(Schema.String)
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
  Flew: { forward: Schema.Finite, right: Schema.Finite, up: Schema.Finite, turn: Schema.Finite },
  WorldReady: {},
  SetHours: { hours: Schema.Finite },
  TogglePlay: {},
  Ticked: {},
  ReceivedCard: { card: Card },
  FailedCard: { id: Schema.String, reason: Schema.String },
  ClosedCard: {},
  Typed: { query: Schema.String },
  ReceivedHits: { hits: Schema.Array(Hit) },
  PickedHit: { hit: Hit },
  WentTo: { preset: Schema.String },
  ResetNorth: {},
  ToggledStats: {},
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
    case "Fly":
      return Message.Flew({ forward: intent.forward, right: intent.right, up: intent.up, turn: intent.turn })
  }
}

const api = (path: string) => fetch(path, { headers: { accept: "application/json" } }).then((r) => {
  if (!r.ok) throw new Error(`HTTP ${r.status}`)
  return r.json() as Promise<unknown>
})

const LoadCard = Command.make("world/LoadCard", { args: { id: Schema.String } }, ({ id }) =>
  Effect.tryPromise(() => api(`/api/v1/places/${encodeURIComponent(id)}`)).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Detail)),
    Effect.map((d) =>
      Message.ReceivedCard({
        card: {
          id: d.hit.place.id,
          name: d.hit.place.name,
          category: d.category.name,
          color: d.hit.color ?? d.category.color ?? "#ec4899",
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
          sub: h.place.area.slice(0, 2).join(" · "),
          color: h.color ?? "#ec4899",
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
    const camera = toCamera(view)
    stage.world?.prefetch(camera.position)
    return Message.Ticked()
  }))

/** Mirrors the view in the address bar, so any view can be shared. */
const SyncHash = Command.make("world/SyncHash", { args: { view: MapView, hours: Schema.Finite } }, ({ view, hours }) =>
  Effect.sync(() => {
    history.replaceState(null, "", `${location.pathname}${location.search}${toHash(view, hours)}`)
    return Message.Ticked()
  }))

/** Appends the label layer into its host element. */
const AttachLabels = Mount.make("AttachLabels", {}, (node: HTMLElement) =>
  Effect.sync(() => {
    if (stage.labels && stage.labels.element.parentElement !== node) node.appendChild(stage.labels.element)
  }))

const PRESETS: Record<string, { readonly view: MapView; readonly hours?: number }> = {
  island: { view: overview },
  downtown: { view: downtown },
  beach: { view: { x: 5250, y: 0, z: 1300, distance: 1300, heading: 0.9, pitch: 1.2, damping: Damping.fly } },
  kalaga: { view: { x: 0, y: 200, z: -5600, distance: 5200, heading: 2.6, pitch: 1.1, damping: Damping.fly } },
  keys: { view: { x: 1400, y: 0, z: 6800, distance: 3800, heading: -0.3, pitch: 1.05, damping: Damping.fly } }
}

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

/** The view that frames a place's card: closer in, centred on the place. */
const framing = (view: MapView, card: Card): MapView => {
  const [x, , z] = toScene(card.x, card.y, 0)
  const y = card.z ?? stage.world?.groundAt(x, z) ?? 0
  return flyTo(view, [x, y, z], { distance: Math.min(Math.max(180, view.distance * 0.7), 900) })
}

const clock = (hours: number) => {
  const h = Math.floor(hours)
  const m = Math.floor((hours - h) * 60)
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`
}

export const WorldApp = Html.component({
  name: "WorldApp",
  model: Schema.Struct({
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
    deepLinked: Schema.Boolean
  }),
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
      deepLinked: location.hash.length > 1
    }),
  update: {
    Panned: ($, { fx, fz, tx, tz }) => $.evolve({ view: (v) => pan(v, [fx, fz], [tx, tz]) }),
    Zoomed: ($, { factor, anchor }) => $.evolve({ view: (v) => zoomAt(v, factor, anchor ?? undefined) }),
    Turned: ($, { heading, pitch }) => $.evolve({ view: (v) => tilt(rotate(v, heading), pitch) }),
    Flung: ($, { vx, vz }) => $.evolve({ view: (v) => fling(v, [vx, vz]) }).run(SyncHash.make({ view: $.model.view, hours: $.model.hours })),
    FlewIn: ($, { x, y, z }) => {
      const view = flyTo($.model.view, [x, y, z], { distance: Math.max(60, $.model.view.distance * 0.3) })
      return $.evolve({ view: () => view }).run(Prefetch.make({ view }))
    },
    Flew: ($, { forward, right, up, turn }) =>
      $.evolve({
        view: (v) => {
          const step = Math.max(4, v.distance * 0.03)
          const s = Math.sin(v.heading)
          const c = Math.cos(v.heading)
          // Forward is away from the camera, along the ground.
          const moved = limit({ ...v, x: v.x - s * forward * step + c * right * step, z: v.z - c * forward * step - s * right * step, damping: 0.25 })
          return rotate(zoomAt(moved, up > 0 ? 0.96 : up < 0 ? 1.04 : 1), turn * 0.03)
        }
      }),
    Tapped: ($, { id }) => {
      if (!id) return $.model.card ? $.evolve({ card: () => null }) : $.model
      if (stage.labels) stage.labels.selected = id
      return $.evolve({ cardLoading: () => true }).run(LoadCard.make({ id }))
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
    ReceivedCard: ($, { card }) => {
      const view = framing($.model.view, card)
      return $.evolve({ card: () => card, cardLoading: () => false, view: () => view }).run(Prefetch.make({ view }))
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
      const view = framing($.model.view, card)
      return $.evolve({ card: () => card, cardLoading: () => false, view: () => view }).run(Prefetch.make({ view }))
    },
    ClosedCard: ($) => {
      if (stage.labels) stage.labels.selected = null
      return $.evolve({ card: () => null })
    },
    Typed: ($, { query }) => {
      const next = $.evolve({ query: () => query })
      return query.trim().length >= 2 ? next.run(RunSearch.make({ query })) : $.evolve({ query: () => query, hits: () => [] })
    },
    ReceivedHits: ($, { hits }) => $.evolve({ hits: () => hits }),
    PickedHit: ($, { hit }) => {
      if (stage.labels) stage.labels.selected = hit.id
      return $.evolve({ hits: () => [], query: () => hit.name, cardLoading: () => true }).run(LoadCard.make({ id: hit.id }))
    },
    WentTo: ($, { preset }) => {
      const p = PRESETS[preset]
      if (!p) return $.model
      return $.evolve({ view: () => p.view, card: () => null }).run(Prefetch.make({ view: p.view }))
    },
    ResetNorth: ($) => $.evolve({ view: (v) => ({ ...v, heading: 0, damping: Damping.fly }) }),
    ToggledStats: ($) => $.evolve({ stats: (s) => !s }),
    Lifecycle: ($, { lifecycle }) => (lifecycle._tag === "FailedScene" ? $.evolve({ error: () => lifecycle.reason }) : $.model)
  },
  view: (h, model) => {
    const sun = sunState(model.hours)
    stage.hours = model.hours
    const compass = `transform: rotate(${(-model.view.heading * 180) / Math.PI}deg)`
    const dayPart = sun.night > 0.6 ? "Night" : sun.golden > 0.3 ? "Golden hour" : sun.elevation > 0 ? "Day" : "Dusk"
    return h.div.class("world").children(
      EffectThreeUi.view(
        {
          scene: scene({
            camera: toCamera(model.view),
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
      h.div.class("gestures").attr("aria-label", "3D map. Drag to move, pinch or scroll to zoom, two fingers or right-drag to turn and tilt, double-tap to fly in.").onMount(WorldControls().pipe(Mount.map(fromIntent))),
      h.header.class("top").children(
        h.a.class("brand").attr("href", "/").children(h.span.class("mark").children(""), h.span.children("Leonida Atlas"), h.em.children("World")),
        h.div.class("search").children(
          h.input
            .attr("type", "search")
            .attr("placeholder", "Search places")
            .attr("aria-label", "Search places")
            .attr("autocomplete", "off")
            .attr("value", model.query)
            .on("input", ({ value }) => Message.Typed({ query: value })),
          model.hits.length > 0 &&
            h.ul.class("hits").children(
              model.hits.map((hit) =>
                h.li.key(hit.id).children(
                  h.button.attr("type", "button").attr("style", `--c:${hit.color}`).on("click", Message.PickedHit({ hit })).children(h.b.children(hit.name), h.small.children(hit.sub))
                )
              )
            )
        )
      ),
      h.p.class("disclaimer").children("Artistic reconstruction from open data · not game footage"),
      h.nav.class("presets").attr("aria-label", "Places to fly to").children(
        ...[["island", "Island"], ["downtown", "Vice City"], ["beach", "Vice Beach"], ["keys", "Keys"], ["kalaga", "Mt Kalaga"]].map(([id, label]) =>
          h.button.attr("type", "button").on("click", Message.WentTo({ preset: id! })).children(label!)
        )
      ),
      h.div.class("tools").children(
        h.button.class("compass").attr("type", "button").attr("aria-label", "Face north").on("click", Message.ResetNorth()).children(h.span.attr("style", compass).children("N"))
      ),
      h.div.class("time").children(
        h.button.class("play").attr("type", "button").attr("aria-label", model.playing ? "Pause the day" : "Play the day").on("click", Message.TogglePlay()).children(model.playing ? "❚❚" : "▶"),
        h.label.children(
          h.span.class("clock").children(clock(model.hours), h.small.children(dayPart)),
          h.input
            .attr("type", "range")
            .attr("min", "0")
            .attr("max", "24")
            .attr("step", "0.05")
            .attr("value", String(model.hours))
            .attr("aria-label", "Time of day")
            .on("input", ({ value }) => Message.SetHours({ hours: Number(value) }))
        ),
        h.div.class("chips").children(
          ...[[6.2, "Dawn"], [12.5, "Noon"], [GOLDEN, "Golden"], [21.5, "Night"]].map(([hours, label]) =>
            h.button.attr("type", "button").on("click", Message.SetHours({ hours: hours as number })).children(label as string)
          )
        )
      ),
      model.card &&
        h.article.class("card").attr("style", `--c:${model.card.color}`).children(
          h.button.class("close").attr("type", "button").attr("aria-label", "Close").on("click", Message.ClosedCard()).children("✕"),
          h.p.class("kind").children(model.card.category),
          h.h2.children(model.card.name),
          h.p.class("area").children(model.card.area.join(" · ")),
          model.card.description && h.p.class("desc").children(model.card.description),
          model.card.hint && h.p.class("hint").children(model.card.hint),
          h.p.class("meta").children(
            `${model.card.x.toFixed(0)}, ${model.card.y.toFixed(0)}${model.card.z !== null ? `, ${model.card.z.toFixed(0)} m` : ""} · ${model.card.confidence} · ${model.card.sources.join(", ")} · `,
            h.a.attr("href", `/?place=${encodeURIComponent(model.card.id)}`).children("Open on the map")
          )
        ),
      model.cardLoading && h.p.class("toast").children("Loading place…"),
      model.error && h.p.class("toast error").attr("role", "alert").children(model.error),
      !model.ready && h.div.class("veil").children(h.p.children("Building Leonida…")),
      model.stats &&
        h.pre.class("stats").children(
          `${info.backend} · ${info.fps.toFixed(0)} fps · ${info.calls} calls · ${(info.triangles / 1000).toFixed(0)}k tris\n` +
            `tiles ${stage.world?.stats.drawn ?? 0}/${stage.world?.stats.ready ?? 0} · pending ${stage.world?.stats.pending ?? 0} · ${((stage.world?.stats.bytes ?? 0) / 1e6).toFixed(2)} MB`
        )
    )
  },
  subscriptions: ($) => [
    $.model.playing && Subscription.make("day", Stream.tick("50 millis").pipe(Stream.map(() => Message.Ticked()))),
    $.model.stats && Subscription.make("stats", Stream.tick("500 millis").pipe(Stream.map(() => Message.Ticked()))),
    !$.model.ready && Subscription.make("ready", Stream.tick("100 millis").pipe(Stream.filter(() => stage.ready), Stream.map(() => Message.WorldReady()))),
    HtmlSubscription.keySequences([
      { key: "Escape", message: Message.ClosedCard(), whileTyping: true },
      { key: "`", message: Message.ToggledStats() }
    ])
  ]
})
