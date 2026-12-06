import { Effect, Layer, Schema, Stream } from "effect"
import { AsyncResult } from "effect/reactivity"
import { Command, Component, Mount, Subscription, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import type { Layer as AtlasLayer } from "../domain/Atlas.ts"
import { PlaceDetail, type PlaceHit, Route, SearchResult, SuggestResult } from "../domain/Queries.ts"
import { GetPlace, LoadCatalog, PlanRoute, Search, Suggest } from "./Client.ts"
import { blipDataUrl, glyphFor } from "./icons.ts"
import { AttachMap, type MapEvent } from "./Map.ts"
import { CHIPS } from "./shell.ts"

/** The 3D view and three.js load in their own chunk, the first time it is opened. */
const Scene3D = Component.lazy("Scene3D", () => import("./Scene3D.ts").then((module) => module.Scene3D))

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
const FOUND_KEY = "leonida-atlas:found:v2"

/** Found collectibles are stored as `category|id`, so progress can be counted per category. */
const foundEntry = (category: string, id: string) => `${category}|${id}`
const isFound = (found: ReadonlyArray<string>, id: string) => found.some((f) => f.endsWith(`|${id}`))
const foundIn = (found: ReadonlyArray<string>, category: string) => found.filter((f) => f.startsWith(`${category}|`)).length
const foundIds = (found: ReadonlyArray<string>) => found.map((f) => f.slice(f.indexOf("|") + 1))

/** The place in the address bar, so a link opens straight to it. */
const placeFromUrl = () => {
  try {
    return new URL(globalThis.location.href).searchParams.get("place")
  } catch {
    return null
  }
}
const ME_KEY = "leonida-atlas:me"

const AppMessage = UiSchema.TaggedEnum({
  TypedQuery: { query: Schema.String },
  SubmittedQuery: {},
  PickedChip: { query: Schema.String },
  RotatedHint: {},
  ClearedQuery: {},
  PressedFocusSearch: {},
  PressedEscape: {},
  ReceivedSearch: { result: SearchResult },
  ReceivedSuggest: { result: SuggestResult },
  FailedRequest: { reason: Schema.String },
  OpenedPlace: { id: Schema.String },
  ReceivedPlace: { detail: PlaceDetail },
  ClosedPlace: {},
  ToggledLayer: { id: Schema.String },
  ToggledPickMe: {},
  ClickedMap: { x: Schema.Finite, y: Schema.Finite },
  ClickedMapPlace: { id: Schema.String, x: Schema.Finite, y: Schema.Finite },
  RequestedRoute: { x: Schema.Finite, y: Schema.Finite },
  ReceivedRoute: { route: Route },
  ClearedRoute: {},
  ToggledFound: { id: Schema.String, category: Schema.String },
  ToggledSheet: {},
  Toggled3D: {}
})
type AppMessage = typeof AppMessage.Type

/** Remembers found collectibles and the player's position in this browser. */
class Remember extends Command.Service<Remember>()("atlas/Remember", {
  args: { found: Schema.Array(Schema.String), me: Schema.NullOr(Point) }
}) {
  static readonly layer = this.toLayer(Effect.succeed(({ found, me }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(FOUND_KEY, JSON.stringify(found))
        localStorage.setItem(ME_KEY, JSON.stringify(me))
      } catch {
        // Storage can be full or disabled; the app keeps working for this visit.
      }
    })))
}

const readStored = <A>(key: string, fallback: A): A => {
  try {
    const raw = globalThis.localStorage?.getItem(key)
    return raw ? (JSON.parse(raw) as A) : fallback
  } catch {
    return fallback
  }
}

const fmtDistance = (m: number) => (m < 1000 ? `${Math.round(m)} m` : `${(m / 1000).toFixed(1)} km`)
const fmtTime = (s: number) => (s < 90 ? `${s} s` : `${Math.round(s / 60)} min`)

const near = (me: { readonly x: number; readonly y: number } | null) => (me ? { x: me.x, y: me.y } : {})

const fromMap = (event: MapEvent): AppMessage =>
  event._tag === "ClickedPlace" ? AppMessage.ClickedMapPlace({ id: event.id, x: event.x, y: event.y }) : AppMessage.ClickedMap({ x: event.x, y: event.y })

const failed = (error: { readonly _tag: string }) => AppMessage.FailedRequest({ reason: String(error._tag) })

type Xy = { readonly x: number; readonly y: number }
const planRoute = (from: Xy, to: Xy) =>
  PlanRoute.make({ query: { fromX: from.x, fromY: from.y, toX: to.x, toY: to.y } }).pipe(Command.match({
    onSuccess: (route) => AppMessage.ReceivedRoute({ route }),
    onFailure: failed
  }))

/** A small white glyph as a CSS background, for HUD buttons. */
const PIN_ICON = `url("data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#e2e8f0" fill-rule="evenodd" d="M12 2a7 7 0 0 0-7 7c0 5.2 7 13 7 13s7-7.8 7-13a7 7 0 0 0-7-7zm0 4.4a2.6 2.6 0 1 1 0 5.2 2.6 2.6 0 0 1 0-5.2z"/></svg>')}")`

const label = "text-[10.5px] font-semibold uppercase tracking-[0.14em]"

export const App = Html.component({
  name: "App",
  model: Schema.Struct({
    query: Schema.String,
    searching: Schema.Boolean,
    search: Schema.NullOr(SearchResult),
    suggest: Schema.NullOr(SuggestResult),
    error: Schema.NullOr(Schema.String),
    place: Schema.NullOr(PlaceDetail),
    hidden: Schema.Array(Schema.String),
    pickingMe: Schema.Boolean,
    me: Schema.NullOr(Point),
    /** Where to route once the player has set their position. */
    routeTo: Schema.NullOr(Point),
    route: Schema.NullOr(Route),
    found: Schema.Array(Schema.String),
    /** On phones the panel is a bottom sheet; collapsed it shows only the search bar. */
    sheetOpen: Schema.Boolean,
    view3d: Schema.Boolean,
    /** Which example the search box suggests right now. */
    hint: Schema.Finite
  }),
  message: AppMessage,
  queries: { catalog: { query: LoadCatalog, args: () => ({}) } }
}).make({
  init: ($) => {
    const start = $.set({
      query: "",
      searching: false,
      search: null,
      suggest: null,
      error: null,
      place: null,
      hidden: [],
      pickingMe: false,
      me: readStored<{ x: number; y: number } | null>(ME_KEY, null),
      routeTo: null,
      route: null,
      found: readStored<Array<string>>(FOUND_KEY, []),
      sheetOpen: false,
      view3d: false,
      hint: 0
    })
    const linked = placeFromUrl()
    return linked
      ? start.run(GetPlace.make({ params: { id: linked } }).pipe(Command.match({ onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }), onFailure: failed })))
      : start
  },
  update: {
    TypedQuery: ($, { query }) => $.evolve({ query }),
    SubmittedQuery: ($) => {
      const q = $.model.query.trim()
      if (q === "") return $.evolve({ search: null, suggest: null, searching: false })
      const point = near($.model.me)
      return $.evolve({ error: null, place: null, searching: true, search: null, suggest: null, sheetOpen: true })
        .run(Suggest.make({ query: { goal: q, limit: 4, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSuggest({ result }), onFailure: failed })))
        .run(Search.make({ query: { q, limit: 30, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSearch({ result }), onFailure: failed })))
        .run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
    },
    PickedChip: ($, { query }) => {
      const point = near($.model.me)
      return $.evolve({ query, error: null, place: null, searching: true, search: null, suggest: null, sheetOpen: true })
        .run(Suggest.make({ query: { goal: query, limit: 4, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSuggest({ result }), onFailure: failed })))
        .run(Search.make({ query: { q: query, limit: 30, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSearch({ result }), onFailure: failed })))
        .run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
    },
    RotatedHint: ($) => $.evolve({ hint: (i) => (i + 1) % CHIPS.length }),
    ClearedQuery: ($) => $.evolve({ query: "", search: null, suggest: null, error: null, searching: false }),
    PressedFocusSearch: ($) => $.run(FocusSearch.make({}).pipe(Command.asNoop)),
    PressedEscape: ($) =>
      $.model.pickingMe ? $.evolve({ pickingMe: false, routeTo: null })
      : $.model.sheetOpen && globalThis.innerWidth < 640 ? $.evolve({ sheetOpen: false })
      : $.model.place ? $.evolve({ place: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
      : $.model.route ? $.evolve({ route: null })
      : $.evolve({ query: "", search: null, suggest: null, searching: false }),
    ReceivedSearch: ($, { result }) => $.evolve({ search: result, searching: false, sheetOpen: true }),
    ReceivedSuggest: ($, { result }) => $.evolve({ suggest: result, sheetOpen: true }),
    FailedRequest: ($, { reason }) => $.evolve({ error: `Couldn't reach the atlas (${reason}). Try again.`, searching: false }),
    OpenedPlace: ($, { id }) =>
      $.run(GetPlace.make({ params: { id } }).pipe(Command.match({ onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }), onFailure: failed }))),
    ReceivedPlace: ($, { detail }) =>
      $.evolve({ place: detail, sheetOpen: true }).run(SyncUrl.make({ place: detail.hit.place.id }).pipe(Command.asNoop)),
    ToggledSheet: ($) => $.evolve({ sheetOpen: (open) => !open }),
    Toggled3D: ($) => $.evolve({ view3d: (on) => !on, sheetOpen: false }),
    ClosedPlace: ($) => $.evolve({ place: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop)),
    ToggledLayer: ($, { id }) => $.evolve({ hidden: (h) => (h.includes(id) ? h.filter((x) => x !== id) : [...h, id]) }),
    ToggledPickMe: ($) => $.evolve({ pickingMe: (p) => !p, routeTo: null, sheetOpen: false }),
    ClickedMap: ($, { x, y }) => {
      if (!$.model.pickingMe) return $.evolve({ sheetOpen: false })
      const me = { x, y }
      const next = $.evolve({ me, pickingMe: false, routeTo: null }).run(Remember.make({ found: $.model.found, me }).pipe(Command.asNoop))
      return $.model.routeTo ? next.run(planRoute(me, $.model.routeTo)) : next
    },
    ClickedMapPlace: ($, { id, x, y }) => {
      if (!$.model.pickingMe) {
        return $.run(GetPlace.make({ params: { id } }).pipe(Command.match({ onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }), onFailure: failed })))
      }
      const me = { x, y }
      const next = $.evolve({ me, pickingMe: false, routeTo: null }).run(Remember.make({ found: $.model.found, me }).pipe(Command.asNoop))
      return $.model.routeTo ? next.run(planRoute(me, $.model.routeTo)) : next
    },
    RequestedRoute: ($, { x, y }) =>
      // No position yet: ask for it on the map, then route.
      $.model.me ? $.run(planRoute($.model.me, { x, y })) : $.evolve({ pickingMe: true, routeTo: { x, y }, sheetOpen: false }),
    ReceivedRoute: ($, { route }) => $.evolve({ route, sheetOpen: false }),
    ClearedRoute: ($) => $.evolve({ route: null }),
    ToggledFound: ($, { id, category }) => {
      const entry = foundEntry(category, id)
      const found = isFound($.model.found, id) ? $.model.found.filter((f) => !f.endsWith(`|${id}`)) : [...$.model.found, entry]
      return $.evolve({ found }).run(Remember.make({ found, me: $.model.me }).pipe(Command.asNoop))
    }
  },
  view: (h, model) => {
    const catalog = AsyncResult.getOrElse(h.queries.catalog, () => null)
    const layers = catalog?.layers ?? []
    const layerById = new Map(layers.map((l) => [l.id, l]))
    const isVisible = (layer: AtlasLayer) => !model.hidden.includes(layer.id)
    const colorOf = (hit: PlaceHit) => layerById.get(hit.layer)?.color ?? "#e5e7eb"
    const blip = (category: string, layer: string, color: string) => h.span.class("blip").attr("style", `background-image:${blipDataUrl(glyphFor(category, layer), color)}`)

    const markers = model.place
      ? [model.place.hit]
      : [...(model.suggest?.options.flatMap((o) => o.places.slice(0, 3)) ?? []), ...(model.search?.hits.slice(0, 20) ?? [])]
    const uniqueMarkers = markers.filter((m, i) => markers.findIndex((n) => n.place.id === m.place.id) === i)

    const HitRow = (hit: PlaceHit) =>
      h.li.key(hit.place.id).children(
        h.button
          .class("group w-full text-left px-3 py-2 rounded-lg hover:bg-white/[0.06] focus:bg-white/10 focus:outline-none flex items-center gap-3 transition-colors")
          .on("click", AppMessage.OpenedPlace({ id: hit.place.id }))
          .children(
            blip(hit.place.category, hit.layer, colorOf(hit)),
            h.span.class("min-w-0 flex-1").children(
              h.span.class("block truncate text-sm text-slate-100 group-hover:text-white").children(hit.place.name),
              h.span.class("block truncate text-xs text-slate-400").children([hit.categoryName, hit.place.area[0]].filter(Boolean).join(" · "))
            ),
            hit.distance !== undefined &&
              h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(`${fmtDistance(hit.distance)} ${hit.direction ?? ""}`),
            isFound(model.found, hit.place.id) && h.span.class("text-emerald-400 text-xs").children("✓")
          )
      )

    const Skeleton = () =>
      h.ul.class("flex flex-col gap-1 px-3").attr("aria-busy", "true").children(
        [0, 1, 2, 3, 4].map((i) =>
          h.li.key(String(i)).class("flex items-center gap-3 py-2").children(
            h.span.class("h-[18px] w-[18px] rounded-full bg-white/[0.07] animate-pulse"),
            h.span.class("flex-1").children(
              h.span.class("block h-3 w-2/3 rounded bg-white/[0.08] animate-pulse"),
              h.span.class("mt-1.5 block h-2.5 w-1/3 rounded bg-white/[0.05] animate-pulse")
            )
          )
        )
      )

    const Results = () =>
      h.div.class("rise flex flex-col gap-4").children(
        model.searching && !model.suggest && Skeleton(),
        model.suggest && model.suggest.options.length > 0 &&
          h.section.children(
            h.ul.class("flex flex-col gap-2").children(
              model.suggest.options.map((option) =>
                h.li.key(option.category.id).class("mx-2 rounded-xl border border-white/[0.06] bg-white/[0.025] p-1").children(
                  h.div.class("flex items-center gap-2 px-2 pt-1.5 pb-0.5").children(
                    h.p.class(`${label} text-amber-300/90`).children(option.category.name),
                    option.title !== option.category.name && h.span.class("truncate text-[11px] text-slate-500").children(option.title)
                  ),
                  h.ul.children(option.places.slice(0, 3).map(HitRow))
                )
              )
            )
          ),
        model.suggest && model.suggest.vehicles.length > 0 &&
          h.section.children(
            h.h2.class(`px-4 ${label} text-lime-300/90`).children("Vehicles"),
            h.ul.class("mt-1").children(
              model.suggest.vehicles.map((v) =>
                h.li.key(v.vehicle.id).children(
                  h.button
                    .class("w-full text-left px-3 py-2 mx-1 rounded-lg hover:bg-white/[0.06] disabled:opacity-50")
                    .disabled(v.spawns.length === 0)
                    .on("click", AppMessage.OpenedPlace({ id: v.spawns[0]?.place.id ?? "" }))
                    .children(
                      h.span.class("block text-sm text-slate-100").children(v.vehicle.name),
                      h.span.class("block text-xs text-slate-400").children(
                        `${v.vehicle.vehicleClass} · ${v.vehicle.spawnCount} spawns${v.spawns[0]?.distance !== undefined ? ` · nearest ${fmtDistance(v.spawns[0].distance)}` : ""}`
                      )
                    )
                )
              )
            )
          ),
        model.search &&
          h.section.children(
            h.h2.class(`px-4 ${label} text-sky-300/90`).children(model.search.hits.length > 0 ? `Places · ${model.search.total}` : "Nothing by that name"),
            h.ul.class("mt-1 px-1").children(model.search.hits.map(HitRow))
          )
      )

    const PlacePanel = (detail: PlaceDetail) => {
      const p = detail.hit.place
      const attrs = Object.entries(p.attributes).filter(([k]) => !["speciesId"].includes(k))
      const color = colorOf(detail.hit)
      return h.article.class("rise flex flex-col gap-3").children(
        h.div.class("flex items-start gap-3 px-4").children(
          h.span.class("blip mt-1 !h-7 !w-7").attr("style", `background-image:${blipDataUrl(glyphFor(p.category, detail.hit.layer), color)}`),
          h.div.class("min-w-0 flex-1").children(
            h.p.class(label).attr("style", `color:${color}`).children(detail.category.name),
            h.h2.class("text-lg font-semibold text-white leading-tight").children(p.name),
            h.p.class("text-xs text-slate-400").children(p.area.join(" · "))
          ),
          h.button.class("rounded-md px-2 py-1 text-slate-400 hover:bg-white/10 hover:text-white").attr("aria-label", "Close").on("click", AppMessage.ClosedPlace()).children("✕")
        ),
        h.div.class("flex flex-wrap items-center gap-2 px-4").children(
          h.button.class("rounded-lg bg-pink-500 px-3 py-1.5 text-sm font-semibold text-white shadow-[0_0_20px_-6px_#ec4899] hover:bg-pink-400 active:scale-[.98] transition").on("click", AppMessage.RequestedRoute({ x: p.position.x, y: p.position.y })).children("Route here"),
          detail.category.collectible &&
            h.button
              .class(`rounded-lg px-3 py-1.5 text-sm font-medium transition active:scale-[.98] ${isFound(model.found, p.id) ? "bg-emerald-500 text-emerald-950" : "bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25"}`)
              .on("click", AppMessage.ToggledFound({ id: p.id, category: p.category }))
              .children(isFound(model.found, p.id) ? "✓ Found" : "Mark found"),
          detail.category.collectible &&
            h.span.class("text-xs tabular-nums text-emerald-300/80").children(`${foundIn(model.found, p.category)} / ${detail.category.total ?? detail.category.count}`)
        ),
        p.description && h.p.class("px-4 text-sm text-slate-200 whitespace-pre-line").children(p.description),
        p.hint && h.p.class("mx-4 rounded-lg border border-amber-300/15 bg-amber-300/[0.06] px-3 py-2 text-sm text-amber-100/90").children(p.hint),
        attrs.length > 0 &&
          h.dl.class("mx-4 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg bg-white/[0.03] p-3 text-sm").children(
            attrs.flatMap(([k, v]) => [h.dt.class("text-slate-400").children(k), h.dd.class("text-slate-100 break-words").children(String(v))])
          ),
        detail.vehicle &&
          h.p.class("px-4 text-sm text-slate-300").children(
            `${detail.vehicle.name} · ${detail.vehicle.vehicleClass}${detail.vehicle.year ? ` · ${detail.vehicle.year}` : ""} · ${detail.vehicle.spawnCount} spawns`
          ),
        p.realWorld && h.p.class("px-4 text-sm text-slate-300").children(`Real-world: ${p.realWorld.name}`),
        detail.nearby.length > 0 &&
          h.section.children(
            h.h3.class(`px-4 ${label} text-slate-500`).children("Nearby"),
            h.ul.class("mt-1 px-1").children(detail.nearby.map(HitRow))
          ),
        h.p.class("px-4 font-mono text-[11px] text-slate-500").children(
          `${p.position.x.toFixed(0)}, ${p.position.y.toFixed(0)}${p.position.z !== undefined ? `, ${p.position.z.toFixed(0)}` : ""} · ${p.confidence} · ${detail.sources.map((s) => s.name).join(", ")} · `,
          h.a.class("underline decoration-slate-600 hover:text-slate-300").attr("href", `/api/places/${encodeURIComponent(p.id)}`).attr("target", "_blank").children("JSON")
        )
      )
    }

    const LayerList = () =>
      h.section.class("flex flex-col gap-1.5").children(
        h.ul.class("grid grid-cols-2 gap-1 px-2").children(
          layers.map((layer) => {
            const count = catalog?.categories.filter((c) => c.layer === layer.id).reduce((n, c) => n + c.count, 0) ?? 0
            const visible = isVisible(layer)
            return h.li.key(layer.id).children(
              h.button
                .class(`flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs transition ${visible ? "text-slate-100 hover:bg-white/[0.06]" : "text-slate-500 opacity-60 hover:opacity-90"}`)
                .attr("aria-pressed", visible ? "true" : "false")
                .attr("title", layer.description)
                .on("click", AppMessage.ToggledLayer({ id: layer.id }))
                .children(
                  h.span.class(`blip ${visible ? "" : "grayscale"}`).attr("style", `background-image:${blipDataUrl(glyphFor("", layer.id), layer.color)}`),
                  h.span.class("flex-1 truncate").children(layer.name),
                  h.span.class("tabular-nums text-slate-500").children(
                    layer.id === "collectibles" && model.found.length > 0 ? `${model.found.length}/${count.toLocaleString()}` : count.toLocaleString()
                  )
                )
            )
          })
        )
      )

    const RoutePanel = (route: Route) =>
      h.section.class("rise mx-2 rounded-xl border border-pink-400/30 bg-pink-500/[0.07] p-3").children(
        h.div.class("flex items-center justify-between").children(
          h.p.class("text-sm font-semibold text-pink-200").children(`${fmtDistance(route.distance)} · ~${fmtTime(route.seconds)}`),
          h.button.class("text-xs text-slate-400 hover:text-white").on("click", AppMessage.ClearedRoute()).children("Clear")
        ),
        h.ol.class("mt-2 flex flex-col gap-1 text-xs text-slate-300").children(route.steps.map((s, i) => h.li.key(String(i)).children(s)))
      )

    const showingResults = model.searching || model.search !== null || model.suggest !== null
    const hint = CHIPS[model.hint % CHIPS.length]!

    const Chips = () =>
      h.div.class("chip-row -mx-3 mt-2.5 flex gap-1.5 overflow-x-auto px-3 pb-0.5").children(
        CHIPS.map((chip, i) =>
          h.button
            .key(chip.label)
            .class(`shrink-0 rounded-full border px-3 py-1 text-xs transition active:scale-95 ${
              model.query === chip.query
                ? "border-amber-300/70 bg-amber-300/15 text-amber-100"
                : i === model.hint % CHIPS.length && model.query === ""
                ? "border-amber-300/40 text-amber-100/90"
                : "border-white/10 bg-white/[0.03] text-slate-300 hover:border-white/25 hover:text-white"
            }`)
            .attr("type", "button")
            .on("click", AppMessage.PickedChip({ query: chip.query }))
            .children(chip.label)
        )
      )

    return h.div.class("relative h-dvh w-full overflow-hidden text-slate-200").children(
      h.div.class("absolute inset-0").children(h.div.class("h-full w-full").onMount(
        AttachMap({
          layers: layers.map((l) => ({ id: l.id, visible: isVisible(l) })),
          dim: uniqueMarkers.length > 0 || model.route !== null,
          markers: uniqueMarkers.map((m) => ({ id: m.place.id, name: m.place.name, x: m.place.position.x, y: m.place.position.y, color: colorOf(m) })),
          focus: model.place ? { x: model.place.hit.place.position.x, y: model.place.hit.place.position.y } : null,
          me: model.me,
          route: model.route?.path ?? [],
          found: foundIds(model.found)
        }).pipe(Mount.map(fromMap))
      )),
      model.view3d && Scene3D(h, {
        key: "scene3d",
        props: { hidden: layers.filter((l) => !isVisible(l)).map((l) => l.id) },
        fallback: (result) =>
          h.div.class("absolute inset-0 z-[2] grid place-items-center bg-[#08131b] text-sm text-slate-400")
            .children(result._tag === "Failure" ? "Couldn't load the 3D view." : "Loading 3D…")
      }),
      h.button
        .class(`absolute right-3 top-3 z-[5] h-9 w-9 rounded-[10px] border text-xs font-bold tracking-wide transition ${model.view3d ? "border-sky-300/60 bg-sky-500 text-white" : "border-white/10 bg-[#08131b]/90 text-slate-200 hover:text-white"}`)
        .attr("type", "button")
        .attr("aria-pressed", model.view3d ? "true" : "false")
        .attr("title", "Places at their real height")
        .on("click", AppMessage.Toggled3D())
        .children(model.view3d ? "2D" : "3D"),
      model.pickingMe &&
        h.div.class("rise pointer-events-none absolute left-1/2 top-4 z-[6] -translate-x-1/2 whitespace-nowrap rounded-full border border-sky-300/40 bg-[#06121a]/95 px-4 py-2 text-sm font-medium text-sky-200 shadow-lg sm:left-[calc(50%+210px)]")
          .children(model.routeTo ? "Tap where you are to route" : "Tap where you are"),
      h.aside
        .class(`absolute inset-x-0 bottom-0 z-10 flex flex-col overflow-hidden rounded-t-2xl border-t border-white/10 bg-[#0a1219] shadow-[0_-12px_40px_rgba(0,0,0,.5)] pb-[env(safe-area-inset-bottom)] sm:inset-x-auto sm:left-3 sm:top-3 sm:bottom-3 sm:w-[400px] sm:rounded-2xl sm:border sm:pb-0 sm:max-h-none sm:shadow-2xl ${model.sheetOpen ? "max-h-[60dvh]" : ""}`)
        .children(
          // The grab handle: phones only, toggles the sheet.
          h.button
            .class("flex w-full justify-center pt-2 pb-1 sm:hidden")
            .attr("aria-label", model.sheetOpen ? "Show the map" : "Show the list")
            .attr("aria-expanded", model.sheetOpen ? "true" : "false")
            .on("click", AppMessage.ToggledSheet())
            .children(h.span.class("h-1.5 w-10 rounded-full bg-white/25")),
          h.header.class("border-b border-white/[0.06] px-3 pb-3 pt-1 sm:pt-3").children(
            h.div.class("mb-2.5 hidden items-center justify-between px-1 sm:flex").children(
              h.h1.class("flex items-center gap-2 text-[13px] font-bold uppercase tracking-[0.2em] text-white").children(
                h.span.class("h-2 w-2 rotate-45 bg-pink-500 shadow-[0_0_10px_#ec4899]"),
                "Leonida Atlas"
              ),
              h.nav.class("flex gap-3 text-[11px] text-slate-500").children(
                h.a.class("hover:text-white").attr("href", "/api/docs").children("API"),
                h.a.class("hover:text-white").attr("href", "/llms.txt").children("MCP"),
                h.a.class("hover:text-white").attr("href", "/about").children("About")
              )
            ),
            h.form.class("flex gap-2").on("submit", AppMessage.SubmittedQuery()).children(
              h.div.class("relative min-w-0 flex-1").children(
                h.input
                  .class("w-full rounded-xl border border-white/10 bg-black/40 py-2.5 pl-3.5 pr-9 text-[15px] text-white placeholder:text-slate-500 focus:border-amber-300/50 focus:bg-black/60 focus:outline-none sm:text-sm")
                  .attr("id", "atlas-search")
                  .attr("type", "search")
                  .attr("enterkeyhint", "search")
                  .attr("autocomplete", "off")
                  .attr("placeholder", `Try “${hint.label}”`)
                  .attr("aria-label", "Search the map, or say what you want to do")
                  .value(model.query)
                  .on("input", ({ value }) => AppMessage.TypedQuery({ query: value })),
                model.query === ""
                  ? h.kbd.class("pointer-events-none absolute right-2.5 top-1/2 hidden -translate-y-1/2 rounded border border-white/15 px-1.5 text-[11px] text-slate-500 sm:block").children("/")
                  : h.button
                    .class("absolute right-1.5 top-1/2 -translate-y-1/2 rounded-md px-2 py-1 text-slate-400 hover:text-white")
                    .attr("type", "button")
                    .attr("aria-label", "Clear")
                    .on("click", AppMessage.ClearedQuery())
                    .children("✕")
              ),
              h.button
                .class(`w-11 rounded-xl border bg-center bg-no-repeat bg-[length:22px] transition ${model.pickingMe ? "border-sky-300/60 bg-sky-500/80" : "border-white/10 bg-white/[0.04] hover:bg-white/10"}`)
                .attr("type", "button")
                .attr("style", `background-image:${PIN_ICON}`)
                .attr("title", model.me ? "Move your position" : "Set your position")
                .attr("aria-label", model.me ? "Move your position" : "Set your position")
                .attr("aria-pressed", model.pickingMe ? "true" : "false")
                .on("click", AppMessage.ToggledPickMe())
            ),
            !model.place && Chips(),
            model.error && h.p.class("mt-2 px-1 text-xs text-rose-300").attr("role", "alert").children(model.error)
          ),
          h.div.class(`${model.sheetOpen ? "flex" : "hidden"} sm:flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto overscroll-contain py-3`).children(
            model.route && RoutePanel(model.route),
            model.place ? PlacePanel(model.place) : showingResults ? Results() : LayerList(),
            (model.place || showingResults) &&
              h.button.class("mx-4 self-start text-xs text-slate-400 hover:text-white").on("click", model.place ? AppMessage.ClosedPlace() : AppMessage.ClearedQuery()).children("← Back")
          ),
          h.footer.class(`${model.sheetOpen ? "block" : "hidden"} sm:block border-t border-white/[0.06] px-4 py-2 text-[10.5px] leading-relaxed text-slate-500`).children(
            h.p.class("hidden sm:block").children(
              h.kbd.class("rounded border border-white/10 px-1").children("/"), " search  ",
              h.kbd.class("rounded border border-white/10 px-1").children("esc"), " back",
              model.found.length > 0 ? ` · ${model.found.length} found` : ""
            ),
            h.p.children("Data: GTAVIMap · gtadb.org (CC BY 4.0) · DurtyFree · gta6help. Fan project, not affiliated with Rockstar Games.")
          )
        )
    )
  },
  subscriptions: ($) => [
    HtmlSubscription.keySequences([
      { key: "/", message: AppMessage.PressedFocusSearch() },
      { key: "Escape", message: AppMessage.PressedEscape(), whileTyping: true }
    ]),
    // The search box cycles through examples while it's empty.
    $.model.query === "" && Subscription.make("hint", Stream.tick("2600 millis").pipe(Stream.drop(1), Stream.map(() => AppMessage.RotatedHint())))
  ]
})

/** Moves keyboard focus to the search box. */
class FocusSearch extends Command.Service<FocusSearch>()("atlas/FocusSearch", { args: {} }) {
  static readonly layer = this.toLayer(Effect.succeed(() =>
    Effect.sync(() => {
      const el = document.getElementById("atlas-search")
      if (el instanceof HTMLInputElement) {
        el.focus()
        el.select()
      }
    })))
}

/** Keeps `?place=` in the address bar in step with the open place. */
class SyncUrl extends Command.Service<SyncUrl>()("atlas/SyncUrl", { args: { place: Schema.NullOr(Schema.String) } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ place }) =>
    Effect.sync(() => {
      const url = new URL(location.href)
      if (place) url.searchParams.set("place", place)
      else url.searchParams.delete("place")
      history.replaceState(null, "", url)
    })))
}

export const AppLayers = Layer.mergeAll(Remember.layer, FocusSearch.layer, SyncUrl.layer)
