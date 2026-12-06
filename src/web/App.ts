import { Effect, Layer, Schema } from "effect"
import { AsyncResult } from "effect/reactivity"
import { Command, Component, Mount, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import type { Layer as AtlasLayer } from "../domain/Atlas.ts"
import { PlaceDetail, type PlaceHit, Route, SearchResult, SuggestResult } from "../domain/Queries.ts"
import { GetPlace, LoadCatalog, PlanRoute, Search, Suggest } from "./Client.ts"
import { AttachMap, type MapEvent } from "./Map.ts"

/** The 3D view and three.js load in their own chunk, the first time it is opened. */
const Scene3D = Component.lazy("Scene3D", () => import("./Scene3D.ts").then((module) => module.Scene3D))

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
const FOUND_KEY = "leonida-atlas:found:v2"

/** Found collectibles are stored as `category|id`, so progress can be counted per category. */
const foundEntry = (category: string, id: string) => `${category}|${id}`
const isFound = (found: ReadonlyArray<string>, id: string) => found.some((f) => f.endsWith(`|${id}`))
const foundIn = (found: ReadonlyArray<string>, category: string) => found.filter((f) => f.startsWith(`${category}|`)).length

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
  Toggled3D: {},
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

export const App = Html.component({
  name: "App",
  model: Schema.Struct({
    query: Schema.String,
    search: Schema.NullOr(SearchResult),
    suggest: Schema.NullOr(SuggestResult),
    error: Schema.NullOr(Schema.String),
    place: Schema.NullOr(PlaceDetail),
    hidden: Schema.Array(Schema.String),
    shown: Schema.Array(Schema.String),
    pickingMe: Schema.Boolean,
    me: Schema.NullOr(Point),
    route: Schema.NullOr(Route),
    found: Schema.Array(Schema.String),
    /** On phones the panel is a bottom sheet; collapsed it shows only the search bar. */
    sheetOpen: Schema.Boolean,
    view3d: Schema.Boolean
  }),
  message: AppMessage,
  queries: { catalog: { query: LoadCatalog, args: () => ({}) } }
}).make({
  init: ($) => {
    const start = $.set({
      query: "",
      search: null,
      suggest: null,
      error: null,
      place: null,
      hidden: [],
      // Dense layers start hidden; every other layer starts shown.
      shown: [],
      pickingMe: false,
      me: readStored<{ x: number; y: number } | null>(ME_KEY, null),
      route: null,
      found: readStored<Array<string>>(FOUND_KEY, []),
      sheetOpen: false,
      view3d: false
    })
    const linked = placeFromUrl()
    return linked
      ? start.run(GetPlace.make({ params: { id: linked } }).pipe(Command.match({
        onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }),
        onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
      })))
      : start
  },
  update: {
    TypedQuery: ($, { query }) => $.evolve({ query }),
    SubmittedQuery: ($) => {
      const q = $.model.query.trim()
      if (q === "") return $.evolve({ search: null, suggest: null })
      const point = near($.model.me)
      return $.evolve({ error: null, place: null })
        .run(Suggest.make({ query: { goal: q, limit: 4, ...point } }).pipe(Command.match({
          onSuccess: (result) => AppMessage.ReceivedSuggest({ result }),
          onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
        })))
        .run(Search.make({ query: { q, limit: 30, ...point } }).pipe(Command.match({
          onSuccess: (result) => AppMessage.ReceivedSearch({ result }),
          onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
        })))
    },
    ClearedQuery: ($) => $.evolve({ query: "", search: null, suggest: null, error: null }),
    PressedFocusSearch: ($) => $.run(FocusSearch.make({}).pipe(Command.asNoop)),
    PressedEscape: ($) =>
      $.model.sheetOpen && globalThis.innerWidth < 640 ? $.evolve({ sheetOpen: false })
      : $.model.place ? $.evolve({ place: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop)) : $.model.route ? $.evolve({ route: null }) : $.evolve({ query: "", search: null, suggest: null, pickingMe: false }),
    ReceivedSearch: ($, { result }) => $.evolve({ search: result, sheetOpen: true }),
    ReceivedSuggest: ($, { result }) => $.evolve({ suggest: result, sheetOpen: true }),
    FailedRequest: ($, { reason }) => $.evolve({ error: `Request failed (${reason})` }),
    OpenedPlace: ($, { id }) =>
      $.run(GetPlace.make({ params: { id } }).pipe(Command.match({
        onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }),
        onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
      }))),
    ReceivedPlace: ($, { detail }) =>
      $.evolve({ place: detail, sheetOpen: true }).run(SyncUrl.make({ place: detail.hit.place.id }).pipe(Command.asNoop)),
    ToggledSheet: ($) => $.evolve({ sheetOpen: (open) => !open }),
    Toggled3D: ($) => $.evolve({ view3d: (on) => !on, sheetOpen: false }),
    ClosedPlace: ($) => $.evolve({ place: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop)),
    ToggledLayer: ($, { id }) =>
      $.evolve({
        hidden: (h) => (h.includes(id) ? h.filter((x) => x !== id) : [...h, id]),
        shown: (s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id])
      }),
    ToggledPickMe: ($) => $.evolve({ pickingMe: (p) => !p, sheetOpen: false }),
    ClickedMap: ($, { x, y }) => {
      if (!$.model.pickingMe) return $.evolve({ sheetOpen: false })
      const me = { x, y }
      return $.evolve({ me, pickingMe: false }).run(Remember.make({ found: $.model.found, me }).pipe(Command.asNoop))
    },
    ClickedMapPlace: ($, { id, x, y }) =>
      $.model.pickingMe
        ? $.evolve({ me: { x, y }, pickingMe: false }).run(Remember.make({ found: $.model.found, me: { x, y } }).pipe(Command.asNoop))
        : $.run(GetPlace.make({ params: { id } }).pipe(Command.match({
          onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }),
          onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
        }))),
    RequestedRoute: ($, { x, y }) => {
      const from = $.model.me
      if (!from) return $.evolve({ error: "Set your position first (📍 button), then route." })
      return $.run(PlanRoute.make({ query: { fromX: from.x, fromY: from.y, toX: x, toY: y } }).pipe(Command.match({
        onSuccess: (route) => AppMessage.ReceivedRoute({ route }),
        onFailure: (error) => AppMessage.FailedRequest({ reason: String(error._tag) })
      })))
    },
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
    const isVisible = (layer: AtlasLayer) => (layer.dense ? model.shown.includes(layer.id) : !model.hidden.includes(layer.id))
    const colorOf = (hit: PlaceHit) => layerById.get(hit.layer)?.color ?? "#e5e7eb"

    const markers = model.place
      ? [model.place.hit]
      : [...(model.suggest?.options.flatMap((o) => o.places.slice(0, 3)) ?? []), ...(model.search?.hits.slice(0, 20) ?? [])]
    const uniqueMarkers = markers.filter((m, i) => markers.findIndex((n) => n.place.id === m.place.id) === i)

    const HitRow = (hit: PlaceHit) =>
      h.li.key(hit.place.id).children(
        h.button
          .class("w-full text-left px-3 py-2 rounded-lg hover:bg-white/5 focus:bg-white/10 focus:outline-none flex items-start gap-3")
          .on("click", AppMessage.OpenedPlace({ id: hit.place.id }))
          .children(
            h.span.class("mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full").attr("style", `background:${colorOf(hit)}`),
            h.span.class("min-w-0 flex-1").children(
              h.span.class("block truncate text-sm text-slate-100").children(hit.place.name),
              h.span.class("block truncate text-xs text-slate-400").children(
                [hit.categoryName, hit.place.area[0]].filter(Boolean).join(" · ")
              )
            ),
            hit.distance !== undefined &&
              h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(`${fmtDistance(hit.distance)} ${hit.direction ?? ""}`),
            isFound(model.found, hit.place.id) && h.span.class("text-emerald-400 text-xs").children("✓")
          )
      )

    const Results = () =>
      h.div.class("flex flex-col gap-4").children(
        model.suggest && model.suggest.options.length > 0 &&
          h.section.children(
            h.h2.class("px-3 text-[11px] font-semibold uppercase tracking-wider text-amber-300/90").children("Options"),
            h.ul.class("mt-1 flex flex-col gap-3").children(
              model.suggest.options.map((option) =>
                h.li.key(option.category.id).class("rounded-xl bg-white/[0.03] p-1").children(
                  h.div.class("px-3 pt-2").children(
                    h.p.class("text-sm font-medium text-slate-100").children(`${option.title}: ${option.category.name}`),
                    h.p.class("text-xs text-slate-400").children(option.why)
                  ),
                  h.ul.children(option.places.slice(0, 3).map(HitRow))
                )
              )
            )
          ),
        model.suggest && model.suggest.vehicles.length > 0 &&
          h.section.children(
            h.h2.class("px-3 text-[11px] font-semibold uppercase tracking-wider text-amber-300/90").children("Vehicles"),
            h.ul.class("mt-1").children(
              model.suggest.vehicles.map((v) =>
                h.li.key(v.vehicle.id).children(
                  h.button
                    .class("w-full text-left px-3 py-2 rounded-lg hover:bg-white/5")
                    .disabled(v.spawns.length === 0)
                    .on("click", AppMessage.OpenedPlace({ id: v.spawns[0]?.place.id ?? "" }))
                    .children(
                      h.span.class("block text-sm text-slate-100").children(v.vehicle.name),
                      h.span.class("block text-xs text-slate-400").children(
                        `${v.vehicle.vehicleClass} · ${v.vehicle.spawnCount} spawn points${v.spawns[0]?.distance !== undefined ? ` · nearest ${fmtDistance(v.spawns[0].distance)}` : ""}`
                      )
                    )
                )
              )
            )
          ),
        model.search &&
          h.section.children(
            h.h2.class("px-3 text-[11px] font-semibold uppercase tracking-wider text-sky-300/90").children(
              model.search.hits.length > 0 ? `Places (${model.search.total})` : "No places match"
            ),
            h.ul.class("mt-1").children(model.search.hits.map(HitRow))
          )
      )

    const PlacePanel = (detail: PlaceDetail) => {
      const p = detail.hit.place
      const attrs = Object.entries(p.attributes).filter(([k]) => !["speciesId"].includes(k))
      return h.article.class("flex flex-col gap-3").children(
        h.div.class("flex items-start justify-between gap-2 px-3").children(
          h.div.children(
            h.p.class("text-[11px] font-semibold uppercase tracking-wider").attr("style", `color:${colorOf(detail.hit)}`).children(detail.category.name),
            h.h2.class("text-lg font-semibold text-white leading-tight").children(p.name),
            h.p.class("text-xs text-slate-400").children(p.area.join(", "))
          ),
          h.button.class("rounded-md px-2 py-1 text-slate-400 hover:bg-white/10 hover:text-white").attr("aria-label", "Close").on("click", AppMessage.ClosedPlace()).children("✕")
        ),
        p.description && h.p.class("px-3 text-sm text-slate-200 whitespace-pre-line").children(p.description),
        p.hint && h.p.class("px-3 text-sm text-amber-200/90").children(`Hint: ${p.hint}`),
        attrs.length > 0 &&
          h.dl.class("mx-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg bg-white/[0.03] p-3 text-sm").children(
            attrs.flatMap(([k, v]) => [h.dt.class("text-slate-400").children(k), h.dd.class("text-slate-100 break-words").children(String(v))])
          ),
        detail.vehicle &&
          h.p.class("px-3 text-sm text-slate-300").children(
            `${detail.vehicle.name} · ${detail.vehicle.vehicleClass}${detail.vehicle.year ? ` · ${detail.vehicle.year}` : ""} · ${detail.vehicle.spawnCount} spawn points`
          ),
        p.realWorld && h.p.class("px-3 text-sm text-slate-300").children(`Real-world counterpart: ${p.realWorld.name}`),
        h.p.class("px-3 font-mono text-xs text-slate-500").children(`x ${p.position.x.toFixed(1)}  y ${p.position.y.toFixed(1)}${p.position.z !== undefined ? `  z ${p.position.z.toFixed(1)}` : ""}`),
        h.div.class("flex flex-wrap gap-2 px-3").children(
          h.button.class("rounded-lg bg-pink-500/90 px-3 py-1.5 text-sm font-medium text-white hover:bg-pink-500").on("click", AppMessage.RequestedRoute({ x: p.position.x, y: p.position.y })).children("Route here"),
          detail.category.collectible &&
            h.button
              .class("rounded-lg bg-emerald-500/15 px-3 py-1.5 text-sm text-emerald-300 hover:bg-emerald-500/25")
              .on("click", AppMessage.ToggledFound({ id: p.id, category: p.category }))
              .children(isFound(model.found, p.id) ? "✓ Found" : "Mark found"),
          detail.category.collectible &&
            h.span.class("self-center text-xs tabular-nums text-emerald-300/80").children(
              `${foundIn(model.found, p.category)} / ${detail.category.total ?? detail.category.count} ${detail.category.name.toLowerCase()} found`
            ),
          h.a.class("rounded-lg bg-white/5 px-3 py-1.5 text-sm text-slate-300 hover:bg-white/10").attr("href", `/api/places/${encodeURIComponent(p.id)}`).attr("target", "_blank").children("JSON")
        ),
        detail.nearby.length > 0 &&
          h.section.children(
            h.h3.class("px-3 text-[11px] font-semibold uppercase tracking-wider text-slate-400").children("Nearby"),
            h.ul.class("mt-1").children(detail.nearby.map(HitRow))
          ),
        h.p.class("px-3 text-xs text-slate-500").children(`Sources: ${detail.sources.map((s) => s.name).join(", ")} · confidence: ${p.confidence}`)
      )
    }

    const LayerList = () =>
      h.section.class("flex flex-col gap-1").children(
        h.h2.class("px-3 text-[11px] font-semibold uppercase tracking-wider text-slate-400").children("Layers"),
        h.ul.class("grid grid-cols-2 gap-1 px-1").children(
          layers.map((layer) => {
            const count = catalog?.categories.filter((c) => c.layer === layer.id).reduce((n, c) => n + c.count, 0) ?? 0
            const visible = isVisible(layer)
            return h.li.key(layer.id).children(
              h.button
                .class(`flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs ${visible ? "bg-white/[0.06] text-slate-100" : "text-slate-500 hover:bg-white/[0.03]"}`)
                .attr("aria-pressed", visible ? "true" : "false")
                .attr("title", layer.description)
                .on("click", AppMessage.ToggledLayer({ id: layer.id }))
                .children(
                  h.span.class("h-2.5 w-2.5 shrink-0 rounded-full").attr("style", `background:${visible ? layer.color : "transparent"};border:1.5px solid ${layer.color}`),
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
      h.section.class("mx-1 rounded-xl border border-pink-400/30 bg-pink-500/5 p-3").children(
        h.div.class("flex items-center justify-between").children(
          h.p.class("text-sm font-medium text-pink-200").children(`${fmtDistance(route.distance)} · ~${fmtTime(route.seconds)} drive`),
          h.button.class("text-xs text-slate-400 hover:text-white").on("click", AppMessage.ClearedRoute()).children("Clear")
        ),
        h.ol.class("mt-2 flex flex-col gap-1 text-xs text-slate-300").children(route.steps.map((s, i) => h.li.key(String(i)).children(s)))
      )

    const showingResults = model.search !== null || model.suggest !== null

    return h.div.class("relative h-dvh w-full overflow-hidden bg-[#0b1d2a] text-slate-200").children(
      h.div.class("absolute inset-0").children(h.div.class("h-full w-full").onMount(
        AttachMap({
          layers: layers.map((l) => ({ id: l.id, color: l.color, dense: l.dense, visible: isVisible(l) })),
          dim: uniqueMarkers.length > 0 || model.route !== null,
          markers: uniqueMarkers.map((m) => ({ id: m.place.id, name: m.place.name, x: m.place.position.x, y: m.place.position.y, color: colorOf(m) })),
          focus: model.place ? { x: model.place.hit.place.position.x, y: model.place.hit.place.position.y } : null,
          me: model.me,
          route: model.route?.path ?? []
        }).pipe(Mount.map(fromMap))
      )),
      model.view3d && Scene3D(h, {
        key: "scene3d",
        props: { hidden: layers.filter((l) => !isVisible(l)).map((l) => l.id) },
        fallback: (result) =>
          h.div.class("absolute inset-0 grid place-items-center bg-[#0b1d2a] text-sm text-slate-400")
            .children(result._tag === "Failure" ? "Couldn't load the 3D view." : "Loading 3D…")
      }),
      h.button
        .class(`absolute right-3 top-[116px] z-[5] rounded-md px-2.5 py-1.5 text-xs font-semibold shadow ${model.view3d ? "bg-sky-500 text-white" : "bg-white text-slate-900 hover:bg-slate-100"}`)
        .attr("type", "button")
        .attr("aria-pressed", model.view3d ? "true" : "false")
        .attr("title", "Show places at their real height")
        .on("click", AppMessage.Toggled3D())
        .children(model.view3d ? "2D" : "3D"),
      h.aside
        .class(`absolute inset-x-0 bottom-0 z-10 flex flex-col overflow-hidden rounded-t-2xl border-t border-white/10 bg-[#0d151c]/95 shadow-2xl backdrop-blur-md pb-[env(safe-area-inset-bottom)] sm:inset-x-auto sm:left-3 sm:top-3 sm:bottom-3 sm:w-[400px] sm:rounded-2xl sm:border sm:pb-0 sm:max-h-none ${model.sheetOpen ? "max-h-[70dvh]" : ""}`)
        .children(
          // The grab handle: phones only, toggles the sheet.
          h.button
            .class("flex w-full justify-center pt-2 pb-1 sm:hidden")
            .attr("aria-label", model.sheetOpen ? "Show the map" : "Show the list")
            .attr("aria-expanded", model.sheetOpen ? "true" : "false")
            .on("click", AppMessage.ToggledSheet())
            .children(h.span.class("h-1.5 w-10 rounded-full bg-white/25")),
          h.header.class("border-b border-white/5 p-3 pt-1 sm:pt-3").children(
            h.div.class("mb-2 hidden items-baseline justify-between px-1 sm:flex").children(
              h.h1.class("text-sm font-semibold tracking-tight text-white").children("Leonida Atlas"),
              h.nav.class("flex gap-3 text-xs text-slate-400").children(
                h.a.class("hover:text-white").attr("href", "/api/docs").children("API"),
                h.a.class("hover:text-white").attr("href", "/llms.txt").children("MCP"),
                h.a.class("hover:text-white").attr("href", "/about").children("About")
              )
            ),
            h.form.class("flex gap-2").on("submit", AppMessage.SubmittedQuery()).children(
              h.input
                .class("min-w-0 flex-1 rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-sm text-white placeholder:text-slate-500 focus:border-sky-400/60 focus:outline-none")
                .attr("id", "atlas-search")
                .attr("type", "search")
                .attr("autocomplete", "off")
                .attr("placeholder", "I want a fast car · rob a store · gun store · Starfish Island")
                .attr("aria-label", "Search the map or describe what you want to do")
                .value(model.query)
                .on("input", ({ value }) => AppMessage.TypedQuery({ query: value })),
              h.button
                .class(`rounded-lg px-2.5 text-sm ${model.pickingMe ? "bg-sky-500 text-white" : "bg-white/5 text-slate-300 hover:bg-white/10"}`)
                .attr("type", "button")
                .attr("title", model.me ? "Move your position (click the map)" : "Set your position (click the map)")
                .attr("aria-pressed", model.pickingMe ? "true" : "false")
                .on("click", AppMessage.ToggledPickMe())
                .children("📍"),
              h.button
                .class("rounded-lg bg-white/5 px-2.5 text-sm text-slate-300 hover:bg-white/10 sm:hidden")
                .attr("type", "button")
                .attr("aria-label", model.sheetOpen ? "Show the map" : "Show the list")
                .on("click", AppMessage.ToggledSheet())
                .children(model.sheetOpen ? "▾" : "▴")
            ),
            model.pickingMe && h.p.class("mt-2 px-1 text-xs text-sky-300").children("Click the map where you are. Results are sorted by distance from there."),
            model.error && h.p.class("mt-2 px-1 text-xs text-rose-300").attr("role", "alert").children(model.error)
          ),
          h.div.class(`${model.sheetOpen ? "flex" : "hidden"} sm:flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto overscroll-contain py-3`).children(
            model.route && RoutePanel(model.route),
            model.place ? PlacePanel(model.place) : showingResults ? Results() : LayerList(),
            (model.place || showingResults) &&
              h.button.class("mx-3 self-start text-xs text-slate-400 hover:text-white").on("click", model.place ? AppMessage.ClosedPlace() : AppMessage.ClearedQuery()).children("← Back")
          ),
          h.footer.class("hidden border-t border-white/5 px-4 py-2 text-[11px] text-slate-500 sm:block").children(
            "/ search · Esc back · click map with 📍 to set position · ",
            `${model.found.length} found`
          )
        )
    )
  },
  subscriptions: () => [
    HtmlSubscription.keySequences([
      { key: "/", message: AppMessage.PressedFocusSearch() },
      { key: "Escape", message: AppMessage.PressedEscape(), whileTyping: true }
    ])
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
