import { Effect, Layer, Schema, Stream } from "effect"
import { AsyncResult } from "effect/reactivity"
import { Command, Component, Mount, Subscription, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import type { Category, Layer as AtlasLayer } from "../domain/Atlas.ts"
import { EntityDetail, EntityPage, type Verification } from "../domain/Knowledge.ts"
import { PlaceDetail, PlaceHit, Route, SearchResult, SuggestResult } from "../domain/Queries.ts"
import { FindEntities, GetEntity, GetPlace, LoadCatalog, Nearby, PlanRoute, Search, Suggest } from "./Client.ts"
import { chapterOf, entityIdsFor, linkedEntities, mergedFacts, placesOf, STATUS_COLOR, STATUS_NAME, TYPE_NAME } from "./Entities.ts"
import { blipDataUrl, glyphFor } from "./icons.ts"
import { AttachMap, type MapEvent } from "./Map.ts"
import { AttachSheet, Snap } from "./Sheet.ts"
import { CHIPS, SHELL_BOUNDS } from "./shell.ts"

/** The 3D view and three.js load in their own chunk, the first time it is opened. */
const Scene3D = Component.lazy("Scene3D", () => import("./Scene3D.ts").then((module) => module.Scene3D))

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
type Xy = { readonly x: number; readonly y: number }
const FOUND_KEY = "leonida-atlas:found:v2"
const ME_KEY = "leonida-atlas:me"

/** Found collectibles are stored as `category|id`, so progress can be counted per category. */
const foundEntry = (category: string, id: string) => `${category}|${id}`
const isFound = (found: ReadonlyArray<string>, id: string) => found.some((f) => f.endsWith(`|${id}`))
const foundIn = (found: ReadonlyArray<string>, category: string) => found.filter((f) => f.startsWith(`${category}|`)).length
const foundIds = (found: ReadonlyArray<string>) => found.map((f) => f.slice(f.indexOf("|") + 1))

/** The middle of the island: where a hunt is measured from before the player says where they are. */
const CENTRE = { x: (SHELL_BOUNDS.minX + SHELL_BOUNDS.maxX) / 2, y: (SHELL_BOUNDS.minY + SHELL_BOUNDS.maxY) / 2 }
const NEAR_ME = /\s*\bnear me\b\s*/i

/** The place in the address bar, so a link opens straight to it. */
const placeFromUrl = () => {
  try {
    return new URL(globalThis.location.href).searchParams.get("place")
  } catch {
    return null
  }
}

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
  ReceivedThings: { page: EntityPage },
  FailedRequest: { reason: Schema.String },
  Ignored: {},
  OpenedPlace: { id: Schema.String },
  ReceivedPlace: { detail: PlaceDetail },
  ReceivedPlaceEntity: { place: Schema.String, detail: EntityDetail },
  ClosedPlace: {},
  OpenedEntity: { id: Schema.String },
  ReceivedEntity: { detail: EntityDetail },
  ClosedEntity: {},
  ToggledLayer: { id: Schema.String },
  ToggledPickMe: {},
  ClickedMap: { x: Schema.Finite, y: Schema.Finite },
  ClickedMapPlace: { id: Schema.String, x: Schema.Finite, y: Schema.Finite },
  RequestedRoute: { x: Schema.Finite, y: Schema.Finite },
  ReceivedRoute: { route: Route },
  ClearedRoute: {},
  ToggledFound: { id: Schema.String, category: Schema.String },
  StartedHunt: { category: Schema.String },
  ReceivedHunt: { category: Schema.String, hits: Schema.Array(PlaceHit), go: Schema.Boolean },
  PressedNearest: {},
  EndedHunt: {},
  ShowedHunt: {},
  SnappedSheet: { snap: Snap },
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
const fmtTime = (s: number) => (s < 90 ? `${Math.round(s)} s` : `${Math.round(s / 60)} min`)
const distance = (a: Xy, b: Xy) => Math.hypot(a.x - b.x, a.y - b.y)
const near = (me: Xy | null) => (me ? { x: me.x, y: me.y } : {})

const fromMap = (event: MapEvent): AppMessage =>
  event._tag === "ClickedPlace" ? AppMessage.ClickedMapPlace({ id: event.id, x: event.x, y: event.y }) : AppMessage.ClickedMap({ x: event.x, y: event.y })

const failed = (error: { readonly _tag: string }) => AppMessage.FailedRequest({ reason: String(error._tag) })

const planRoute = (from: Xy, to: Xy) =>
  PlanRoute.make({ query: { fromX: from.x, fromY: from.y, toX: to.x, toY: to.y } }).pipe(Command.match({
    onSuccess: (route) => AppMessage.ReceivedRoute({ route }),
    onFailure: failed
  }))

const getPlace = (id: string) =>
  GetPlace.make({ params: { id } }).pipe(Command.match({ onSuccess: (detail) => AppMessage.ReceivedPlace({ detail }), onFailure: failed }))

const getEntity = (id: string) =>
  GetEntity.make({ params: { id } }).pipe(Command.match({ onSuccess: (detail) => AppMessage.ReceivedEntity({ detail }), onFailure: failed }))

/** A place's entities load beside it; the ones that don't exist are simply absent. */
const placeEntity = (place: string, id: string) =>
  GetEntity.make({ params: { id } }).pipe(Command.match({
    onSuccess: (detail) => AppMessage.ReceivedPlaceEntity({ place, detail }),
    onFailure: () => AppMessage.Ignored()
  }))

const loadHunt = (category: string, from: Xy, go: boolean) =>
  Nearby.make({ query: { x: from.x, y: from.y, radius: 40000, category, limit: 200 } }).pipe(Command.match({
    onSuccess: (hits) => AppMessage.ReceivedHunt({ category, hits, go }),
    onFailure: failed
  }))

/** Where the sheet goes when the handle is tapped. */
const nextSnap = (snap: Snap): Snap => (snap === "peek" ? "half" : snap === "half" ? "peek" : "half")

/** A small white glyph as a CSS background, for HUD buttons. */
const glyphUrl = (path: string) =>
  `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#e2e8f0" fill-rule="evenodd" d="${path}"/></svg>`)}")`
const PIN_ICON = glyphUrl("M12 2a7 7 0 0 0-7 7c0 5.2 7 13 7 13s7-7.8 7-13a7 7 0 0 0-7-7zm0 4.4a2.6 2.6 0 1 1 0 5.2 2.6 2.6 0 0 1 0-5.2z")

const AppModel = Schema.Struct({
    query: Schema.String,
    searching: Schema.Boolean,
    search: Schema.NullOr(SearchResult),
    suggest: Schema.NullOr(SuggestResult),
    things: Schema.NullOr(EntityPage),
    /** Sort results by distance from the player ("… near me"). */
    nearMe: Schema.Boolean,
    error: Schema.NullOr(Schema.String),
    place: Schema.NullOr(PlaceDetail),
    /** Entities describing the open place (its robbery, vehicle, collectible set…). */
    placeEntities: Schema.Array(EntityDetail),
    entity: Schema.NullOr(EntityDetail),
    hidden: Schema.Array(Schema.String),
    pickingMe: Schema.Boolean,
    me: Schema.NullOr(Point),
    /** What to do once the player has said where they are. */
    routeTo: Schema.NullOr(Point),
    pendingQuery: Schema.NullOr(Schema.String),
    nearestAfterPick: Schema.Boolean,
    route: Schema.NullOr(Route),
    found: Schema.Array(Schema.String),
    /** The collectible set being hunted, its places by distance, and the one being routed to. */
    hunt: Schema.NullOr(Schema.String),
    huntHits: Schema.Array(PlaceHit),
    huntTarget: Schema.NullOr(Schema.String),
    sheet: Snap,
    view3d: Schema.Boolean,
    /** Which example the search box suggests right now. */
    hint: Schema.Finite
  })
type AppModel = typeof AppModel.Type

/**
 * What a search needs: the fields it sets and the requests it makes, or null
 * when it is "… near me" and the player's position isn't known yet.
 */
const searchPlan = (raw: string, me: Xy | null) => {
  const q = raw.replace(NEAR_ME, " ").trim()
  const nearMe = NEAR_ME.test(raw)
  if (nearMe && !me) return null
  const fields: Partial<AppModel> = {
    query: raw,
    nearMe,
    error: null,
    place: null,
    placeEntities: [],
    entity: null,
    searching: true,
    search: null,
    suggest: null,
    things: null,
    sheet: "half"
  }
  const point = near(me)
  const sync = SyncUrl.make({ place: null }).pipe(Command.asNoop)
  if (q === "" && me) {
    // "near me" on its own: what's around.
    const around = Nearby.make({ query: { x: me.x, y: me.y, radius: 600, limit: 40 } }).pipe(Command.match({
      onSuccess: (hits) => AppMessage.ReceivedSearch({ result: { query: raw, total: hits.length, hits, categories: [], regions: [] } }),
      onFailure: failed
    }))
    return { fields, commands: [sync, around] }
  }
  return {
    fields,
    commands: [
      sync,
      Suggest.make({ query: { goal: q, limit: 4, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSuggest({ result }), onFailure: failed })),
      Search.make({ query: { q, limit: 30, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSearch({ result }), onFailure: failed })),
      FindEntities.make({ query: { q, limit: 6 } }).pipe(Command.match({ onSuccess: (page) => AppMessage.ReceivedThings({ page }), onFailure: () => AppMessage.Ignored() }))
    ]
  }
}

/** The player said where they are: remember it, then do whatever was waiting on it. */
const placedMePlan = (model: AppModel, me: Xy) => {
  const pending = model.pendingQuery ? searchPlan(model.pendingQuery, me) : null
  const fields: Partial<AppModel> = { ...pending?.fields, me, pickingMe: false, routeTo: null, pendingQuery: null, nearestAfterPick: false }
  return {
    fields,
    commands: [
      Remember.make({ found: model.found, me }).pipe(Command.asNoop),
      ...(model.routeTo ? [planRoute(me, model.routeTo)] : []),
      ...(model.hunt ? [loadHunt(model.hunt, me, model.nearestAfterPick)] : []),
      ...(pending?.commands ?? [])
    ]
  }
}

/** The nearest unfound place of the hunt, measured from the player. */
const nearestUnfound = (hits: ReadonlyArray<PlaceHit>, found: ReadonlyArray<string>, from: Xy) =>
  hits.filter((h) => !isFound(found, h.place.id)).sort((a, b) => distance(a.place.position, from) - distance(b.place.position, from))[0]

export const App = Html.component({
  name: "App",
  model: AppModel,
  message: AppMessage,
  queries: { catalog: { query: LoadCatalog, args: () => ({}) } }
}).make({
  init: ($) => {
    const start = $.set({
      query: "",
      searching: false,
      search: null,
      suggest: null,
      things: null,
      nearMe: false,
      error: null,
      place: null,
      placeEntities: [],
      entity: null,
      hidden: [],
      pickingMe: false,
      me: readStored<Xy | null>(ME_KEY, null),
      routeTo: null,
      pendingQuery: null,
      nearestAfterPick: false,
      route: null,
      found: readStored<Array<string>>(FOUND_KEY, []),
      hunt: null,
      huntHits: [],
      huntTarget: null,
      sheet: "peek",
      view3d: false,
      hint: 0
    })
    const linked = placeFromUrl()
    return linked ? start.run(getPlace(linked)) : start
  },
  update: {
      TypedQuery: ($, { query }) => $.evolve({ query }),
      SubmittedQuery: ($) => {
        const q = $.model.query.trim()
        if (q === "") return $.evolve({ search: null, suggest: null, things: null, searching: false })
        // Enter again on the same words opens the top result.
        const first = $.model.suggest?.options[0]?.places[0] ?? $.model.search?.hits[0]
        if (first && $.model.search && ($.model.search.query === q || $.model.search.query === q.replace(NEAR_ME, " ").trim())) {
          return $.run(getPlace(first.place.id))
        }
        const plan = searchPlan(q, $.model.me)
        return plan ? $.evolve(plan.fields).run(...plan.commands) : $.evolve({ query: q, pickingMe: true, pendingQuery: q, sheet: "peek" })
      },
      PickedChip: ($, { query }) => {
        const plan = searchPlan(query, $.model.me)
        return plan ? $.evolve(plan.fields).run(...plan.commands) : $.evolve({ query, pickingMe: true, pendingQuery: query, sheet: "peek" })
      },
      RotatedHint: ($) => $.evolve({ hint: (i) => i + 1 }),
      ClearedQuery: ($) => $.evolve({ query: "", search: null, suggest: null, things: null, error: null, searching: false, nearMe: false }),
      PressedFocusSearch: ($) => $.run(FocusSearch.make({}).pipe(Command.asNoop)),
      PressedEscape: ($) =>
        $.model.pickingMe ? $.evolve({ pickingMe: false, routeTo: null, pendingQuery: null, nearestAfterPick: false })
        : $.model.place ? $.evolve({ place: null, placeEntities: [] }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        : $.model.entity ? $.evolve({ entity: null })
        : $.model.search || $.model.suggest || $.model.searching ? $.evolve({ query: "", search: null, suggest: null, things: null, searching: false, nearMe: false })
        : $.model.route ? $.evolve({ route: null, huntTarget: null })
        : $.model.hunt ? $.evolve({ hunt: null, huntHits: [], huntTarget: null })
        : $.evolve({ sheet: "peek" }),
      ReceivedSearch: ($, { result }) => {
        const me = $.model.me
        const hits = $.model.nearMe && me ? [...result.hits].sort((a, b) => distance(a.place.position, me) - distance(b.place.position, me)) : result.hits
        return $.evolve({ search: { ...result, hits }, searching: false })
      },
      ReceivedSuggest: ($, { result }) => $.evolve({ suggest: result }),
      ReceivedThings: ($, { page }) => $.evolve({ things: page }),
      FailedRequest: ($, { reason }) => $.evolve({ error: `Couldn't reach the atlas (${reason}). Try again.`, searching: false }),
      Ignored: ($) => $,
      OpenedPlace: ($, { id }) => $.run(getPlace(id)),
      ReceivedPlace: ($, { detail }) => {
        const id = detail.hit.place.id
        return $.evolve({ place: detail, placeEntities: [], sheet: $.model.sheet === "full" ? "full" : "half" })
          .run(SyncUrl.make({ place: id }).pipe(Command.asNoop), ...entityIdsFor(detail).map((entityId) => placeEntity(id, entityId)))
      },
      ReceivedPlaceEntity: ($, { place, detail }) =>
        $.model.place?.hit.place.id === place && !$.model.placeEntities.some((e) => e.entity.id === detail.entity.id)
          ? $.evolve({ placeEntities: (list) => [...list, detail] })
          : $,
      ClosedPlace: ($) => $.evolve({ place: null, placeEntities: [] }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop)),
      OpenedEntity: ($, { id }) => $.run(getEntity(id)),
      ReceivedEntity: ($, { detail }) =>
        $.evolve({ entity: detail, place: null, placeEntities: [], sheet: $.model.sheet === "full" ? "full" : "half" }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop)),
      ClosedEntity: ($) => $.evolve({ entity: null }),
      SnappedSheet: ($, { snap }) => $.evolve({ sheet: snap }),
      ToggledSheet: ($) => $.evolve({ sheet: nextSnap }),
      Toggled3D: ($) => $.evolve({ view3d: (on) => !on, sheet: "peek" }),
      ToggledLayer: ($, { id }) => $.evolve({ hidden: (h) => (h.includes(id) ? h.filter((x) => x !== id) : [...h, id]) }),
      ToggledPickMe: ($) => $.evolve({ pickingMe: (p) => !p, routeTo: null, pendingQuery: null, nearestAfterPick: false, sheet: "peek" }),
      ClickedMap: ($, { x, y }) => {
        if ($.model.pickingMe) {
          const plan = placedMePlan($.model, { x, y })
          return $.evolve(plan.fields).run(...plan.commands)
        }
        return $.model.sheet === "peek" ? $ : $.evolve({ sheet: "peek" })
      },
      ClickedMapPlace: ($, { id, x, y }) => {
        if (!$.model.pickingMe) return $.run(getPlace(id))
        const plan = placedMePlan($.model, { x, y })
        return $.evolve(plan.fields).run(...plan.commands)
      },
      RequestedRoute: ($, { x, y }) =>
        // No position yet: ask for it on the map, then route.
        $.model.me ? $.run(planRoute($.model.me, { x, y })) : $.evolve({ pickingMe: true, routeTo: { x, y }, sheet: "peek" }),
      ReceivedRoute: ($, { route }) => $.evolve({ route, sheet: $.model.hunt && !$.model.place ? $.model.sheet : "peek" }),
      ClearedRoute: ($) => $.evolve({ route: null, huntTarget: null }),
      ToggledFound: ($, { id, category }) => {
        const was = isFound($.model.found, id)
        const found = was ? $.model.found.filter((f) => !f.endsWith(`|${id}`)) : [...$.model.found, foundEntry(category, id)]
        const next = $.evolve({ found }).run(Remember.make({ found, me: $.model.me }).pipe(Command.asNoop))
        // Found the one being routed to: the route ends there.
        return !was && $.model.huntTarget === id ? next.evolve({ huntTarget: null, route: null }) : next
      },
      StartedHunt: ($, { category }) =>
        $.evolve({ hunt: category, huntHits: [], huntTarget: null, route: null, place: null, placeEntities: [], entity: null, search: null, suggest: null, things: null, query: "", sheet: "half" })
          .run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
          .run(loadHunt(category, $.model.me ?? CENTRE, false)),
      ReceivedHunt: ($, { category, hits, go }) => {
        if ($.model.hunt !== category) return $
        const next = $.evolve({ huntHits: hits })
        const me = $.model.me
        const target = go && me ? nearestUnfound(hits, $.model.found, me) : undefined
        return target ? next.evolve({ huntTarget: target.place.id }).run(planRoute(me!, target.place.position)) : next
      },
      PressedNearest: ($) => {
        const me = $.model.me
        if (!me) return $.evolve({ pickingMe: true, nearestAfterPick: true, sheet: "peek" })
        const target = nearestUnfound($.model.huntHits, $.model.found, me)
        return target ? $.evolve({ huntTarget: target.place.id }).run(planRoute(me, target.place.position)) : $
      },
      ShowedHunt: ($) =>
        $.evolve({ place: null, placeEntities: [], entity: null, search: null, suggest: null, things: null, query: "", searching: false, sheet: "half" })
          .run(SyncUrl.make({ place: null }).pipe(Command.asNoop)),
      EndedHunt: ($) => $.evolve({ hunt: null, huntHits: [], huntTarget: null, route: null })
  },
  view: (h, model) => {
    const catalog = AsyncResult.getOrElse(h.queries.catalog, () => null)
    const layers = catalog?.layers ?? []
    const layerById = new Map(layers.map((l) => [l.id, l]))
    const categoryById = new Map((catalog?.categories ?? []).map((c) => [c.id, c]))
    const isVisible = (layer: AtlasLayer) => !model.hidden.includes(layer.id)
    const colorOf = (hit: PlaceHit) => layerById.get(hit.layer)?.color ?? "#e5e7eb"
    const blipStyle = (category: string, layer: string, color: string) => `background-image:${blipDataUrl(glyphFor(category, layer), color)}`
    const blip = (category: string, layer: string, color: string, extra = "") => h.span.class(`blip ${extra}`).attr("style", blipStyle(category, layer, color))
    const huntCategory = model.hunt ? categoryById.get(model.hunt) : undefined
    const totalOf = (c: Category) => c.total ?? c.count
    const ring = (found: number, total: number, color: string, size: number) =>
      h.span
        .class("ring")
        .attr("style", `--p:${total > 0 ? Math.min(1, found / total) : 0};--c:${color};width:${size}px;height:${size}px`)
        .attr("role", "img")
        .attr("aria-label", `${found} of ${total}`)

    // What the map highlights: the open place, an entity's places, results, or the hunt.
    const entityPlaces = model.entity ? placesOf(model.entity).slice(0, 60) : []
    const resultHits = [...(model.suggest?.options.flatMap((o) => o.places.slice(0, 3)) ?? []), ...(model.search?.hits.slice(0, 20) ?? [])]
    const huntOpen = model.huntHits.filter((hit) => !isFound(model.found, hit.place.id))
    const markers = model.place
      ? [{ id: model.place.hit.place.id, name: model.place.hit.place.name, ...model.place.hit.place.position, color: colorOf(model.place.hit) }]
      : model.entity
      ? entityPlaces.map((p) => ({ ...p, color: "#f472b6" }))
      : resultHits.length > 0
      ? resultHits.map((m) => ({ id: m.place.id, name: m.place.name, ...m.place.position, color: colorOf(m) }))
      : huntOpen.map((m) => ({ id: m.place.id, name: m.place.name, ...m.place.position, color: colorOf(m) }))
    const uniqueMarkers = markers
      .filter((m, i) => markers.findIndex((n) => n.id === m.id) === i)
      .map((m) => ({ id: m.id, name: m.name, x: m.x, y: m.y, color: m.color }))

    const StatusDot = (status: Verification) =>
      h.span.class("status-dot").attr("style", `--s:${STATUS_COLOR[status]}`).attr("title", STATUS_NAME[status]).attr("aria-label", STATUS_NAME[status])

    const HitRow = (hit: PlaceHit, extra?: { readonly check?: boolean }) =>
      h.li.key(hit.place.id).class("flex items-center").children(
        h.button
          .class("row group min-w-0 flex-1")
          .on("click", AppMessage.OpenedPlace({ id: hit.place.id }))
          .children(
            blip(hit.place.category, hit.layer, colorOf(hit)),
            h.span.class("min-w-0 flex-1").children(
              h.span.class("block truncate text-[15px] text-slate-100 group-hover:text-white").children(hit.place.name),
              h.span.class("block truncate text-xs text-slate-400").children([hit.categoryName, hit.place.area[0]].filter(Boolean).join(", "))
            ),
            model.me
              ? h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(fmtDistance(distance(hit.place.position, model.me)))
              : hit.distance !== undefined && h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(fmtDistance(hit.distance)),
            !extra?.check && isFound(model.found, hit.place.id) && h.span.class("tick on").attr("aria-label", "Found")
          ),
        extra?.check &&
          h.button
            .class(`check ${isFound(model.found, hit.place.id) ? "on" : ""}`)
            .attr("aria-label", isFound(model.found, hit.place.id) ? `${hit.place.name}: found` : `Mark ${hit.place.name} found`)
            .attr("aria-pressed", isFound(model.found, hit.place.id) ? "true" : "false")
            .on("click", AppMessage.ToggledFound({ id: hit.place.id, category: hit.place.category }))
      )

    const Skeleton = () =>
      h.ul.class("flex flex-col gap-1 px-3").attr("aria-busy", "true").children(
        [0, 1, 2, 3, 4].map((i) =>
          h.li.key(String(i)).class("flex items-center gap-3 py-3").children(
            h.span.class("h-[22px] w-[22px] rounded-full bg-white/[0.07] animate-pulse"),
            h.span.class("flex-1").children(
              h.span.class("block h-3 w-2/3 rounded bg-white/[0.08] animate-pulse"),
              h.span.class("mt-1.5 block h-2.5 w-1/3 rounded bg-white/[0.05] animate-pulse")
            )
          )
        )
      )

    const GroupTitle = (text: string, color: string, aside?: string) =>
      h.div.class("flex items-baseline gap-2 px-4 pb-1").children(
        h.h2.class("text-[13px] font-semibold").attr("style", `color:${color}`).children(text),
        aside && h.span.class("truncate text-xs text-slate-500").children(aside)
      )

    const ThingRow = (thing: { readonly id: string; readonly name: string; readonly type: string }, chapter?: number | null) =>
      h.li.key(thing.id).children(
        h.button.class("row group w-full").on("click", AppMessage.OpenedEntity({ id: thing.id })).children(
          h.span.class("type-tag").children(TYPE_NAME[thing.type] ?? thing.type),
          h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100 group-hover:text-white").children(thing.name),
          chapter != null && h.span.class("chapter").children(`Ch ${chapter}`)
        )
      )

    const Results = () => {
      const suggested = new Set((model.suggest?.vehicles ?? []).map((v) => `vehicle:${v.vehicle.id}`))
      const things = (model.things?.items ?? []).filter((e) => e.type !== "region" && !suggested.has(e.id))
      const nothing = model.search && model.search.hits.length === 0 && !model.suggest?.options.length && things.length === 0
      return h.div.class("rise flex flex-col gap-5").children(
        model.searching && !model.suggest && !model.search && Skeleton(),
        model.suggest && model.suggest.options.length > 0 &&
          h.ul.class("flex flex-col gap-4").children(
            model.suggest.options.map((option) => {
              const color = layerById.get(option.category.layer)?.color ?? "#e2e8f0"
              return h.li.key(option.category.id).children(
                GroupTitle(option.category.name, color, option.title !== option.category.name ? option.title : undefined),
                h.ul.class("px-1").children(option.places.slice(0, 3).map((hit) => HitRow(hit)))
              )
            })
          ),
        things.length > 0 &&
          h.section.children(
            GroupTitle("In the game", "#c4b5fd"),
            h.ul.class("px-1").children(things.map((e) => ThingRow(e, chapterOf(e).chapter)))
          ),
        model.suggest && model.suggest.vehicles.length > 0 &&
          h.section.children(
            GroupTitle("Vehicles", "#a3e635"),
            h.ul.class("px-1").children(
              model.suggest.vehicles.map((v) =>
                h.li.key(v.vehicle.id).children(
                  h.button
                    .class("row group w-full disabled:opacity-50")
                    .on("click", AppMessage.OpenedEntity({ id: `vehicle:${v.vehicle.id}` }))
                    .children(
                      h.span.class("type-tag").children(v.vehicle.vehicleClass),
                      h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100").children(v.vehicle.name),
                      h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(
                        v.spawns[0]?.distance !== undefined ? fmtDistance(v.spawns[0].distance) : `${v.vehicle.spawnCount}`
                      )
                    )
                )
              )
            )
          ),
        model.search && model.search.hits.length > 0 &&
          h.section.children(
            GroupTitle(model.nearMe ? "Closest" : "Places", "#7dd3fc", model.search.total > model.search.hits.length ? `${model.search.total}` : undefined),
            h.ul.class("px-1").children(model.search.hits.map((hit) => HitRow(hit)))
          ),
        nothing && h.p.class("px-4 py-6 text-center text-sm text-slate-400").children(`Nothing for “${model.query}”. Try a chip below the search.`)
      )
    }

    const Facts = (details: ReadonlyArray<EntityDetail>) => {
      const facts = details.flatMap((d) => mergedFacts(d.entity).map((f) => ({ ...f, key: `${d.entity.id}:${f.key}` })))
      if (facts.length === 0) return false
      return h.dl.class("facts mx-4").children(
        facts.slice(0, 12).map((f) =>
          h.div.key(f.key).class(`fact ${f.value.length > 28 ? "wide" : ""}`).children(
            h.dt.children(f.label, StatusDot(f.status)),
            h.dd.children(f.value)
          )
        )
      )
    }

    const Chapter = (details: ReadonlyArray<EntityDetail>) => {
      const known = details.map((d) => chapterOf(d.entity)).find((c) => c.chapter !== null)
      const c = known ?? (details.length > 0 ? { chapter: null, status: "unknown" as const } : null)
      if (!c) return false
      return h.span.class(`chapter ${c.chapter === null ? "muted" : ""}`).attr("title", STATUS_NAME[c.status]).children(
        c.chapter === null ? "Chapter ?" : `Chapter ${c.chapter}`,
        StatusDot(c.status)
      )
    }

    const Linked = (details: ReadonlyArray<EntityDetail>, skip: ReadonlyArray<string>) => {
      const links = details.flatMap(linkedEntities).filter((l, i, all) => !skip.includes(l.id) && all.findIndex((x) => x.id === l.id) === i).slice(0, 12)
      if (links.length === 0) return false
      return h.div.class("flex flex-wrap gap-2 px-4").children(
        links.map((l) =>
          h.button.key(l.id).class("link-chip").on("click", AppMessage.OpenedEntity({ id: l.id })).children(
            h.span.class("type-tag").children(TYPE_NAME[l.type] ?? l.type),
            l.name
          )
        )
      )
    }

    const PlaceCard = (detail: PlaceDetail) => {
      const p = detail.hit.place
      const color = colorOf(detail.hit)
      const found = isFound(model.found, p.id)
      const attrs = Object.entries(p.attributes).filter(([k]) => !["speciesId"].includes(k))
      const entities = model.placeEntities
      return h.article.class("rise flex flex-col gap-4 pb-2").attr("style", `--accent:${color}`).children(
        h.header.class("card-head").children(
          blip(p.category, detail.hit.layer, color, "big"),
          h.div.class("min-w-0 flex-1").children(
            h.p.class("text-[13px] font-semibold").attr("style", `color:${color}`).children(detail.category.name),
            h.h2.class("text-[22px] font-semibold leading-tight tracking-[-0.01em] text-white").children(p.name),
            h.p.class("mt-0.5 truncate text-[13px] text-slate-400").children(
              [p.area[0], model.me ? `${fmtDistance(distance(p.position, model.me))} away` : null].filter(Boolean).join(", ")
            )
          ),
          h.button.class("close").attr("aria-label", "Close").on("click", AppMessage.ClosedPlace())
        ),
        h.div.class("flex items-center gap-2 px-4").children(
          h.button.class("btn primary").on("click", AppMessage.RequestedRoute({ x: p.position.x, y: p.position.y })).children("Route"),
          detail.category.collectible &&
            h.button
              .class(`btn ${found ? "found" : ""}`)
              .attr("aria-pressed", found ? "true" : "false")
              .on("click", AppMessage.ToggledFound({ id: p.id, category: p.category }))
              .children(found ? "Found" : "Mark found"),
          detail.category.collectible && model.hunt !== p.category &&
            h.button.class("btn ghost").on("click", AppMessage.StartedHunt({ category: p.category })).children(
              ring(foundIn(model.found, p.category), totalOf(detail.category), color, 18),
              `${foundIn(model.found, p.category)}/${totalOf(detail.category)}`
            ),
          Chapter(entities)
        ),
        p.hint && h.p.class("callout mx-4").children(p.hint),
        Facts(entities),
        p.description && h.p.class("px-4 text-[15px] leading-relaxed text-slate-200 whitespace-pre-line").children(p.description),
        attrs.length > 0 && entities.length === 0 &&
          h.dl.class("facts mx-4").children(
            attrs.map(([k, v]) => h.div.key(k).class("fact").children(h.dt.children(k), h.dd.children(String(v))))
          ),
        detail.vehicle &&
          h.button.class("link-chip mx-4 self-start").on("click", AppMessage.OpenedEntity({ id: `vehicle:${detail.vehicle.id}` })).children(
            h.span.class("type-tag").children(detail.vehicle.vehicleClass),
            `${detail.vehicle.name}${detail.vehicle.year ? ` (${detail.vehicle.year})` : ""}`
          ),
        Linked(entities.filter((e) => e.entity.type !== "collectible"), detail.vehicle ? [`vehicle:${detail.vehicle.id}`] : []),
        detail.nearby.length > 0 &&
          h.section.children(GroupTitle("Nearby", "#94a3b8"), h.ul.class("px-1").children(detail.nearby.slice(0, 8).map((hit) => HitRow(hit)))),
        h.p.class("px-4 text-[11px] text-slate-500").children(
          `${p.position.x.toFixed(0)}, ${p.position.y.toFixed(0)}${p.position.z !== undefined ? `, ${p.position.z.toFixed(0)}` : ""} · ${detail.sources.map((s) => s.name).join(", ")} · `,
          h.a.class("underline decoration-slate-600 hover:text-slate-300").attr("href", detail.hit.url).children("Page")
        )
      )
    }

    const EntityCard = (detail: EntityDetail) => {
      const e = detail.entity
      const places = placesOf(detail)
      return h.article.class("rise flex flex-col gap-4 pb-2").attr("style", "--accent:#c4b5fd").children(
        h.header.class("card-head").children(
          h.span.class("type-tag big").children(TYPE_NAME[e.type] ?? e.type),
          h.div.class("min-w-0 flex-1").children(
            h.h2.class("text-[22px] font-semibold leading-tight tracking-[-0.01em] text-white").children(e.name),
            e.area && e.area.length > 0 && h.p.class("mt-0.5 truncate text-[13px] text-slate-400").children(e.area[0])
          ),
          h.button.class("close").attr("aria-label", "Close").on("click", AppMessage.ClosedEntity())
        ),
        h.div.class("flex flex-wrap items-center gap-2 px-4").children(
          places.length === 1 && h.button.class("btn primary").on("click", AppMessage.RequestedRoute({ x: places[0]!.x, y: places[0]!.y })).children("Route"),
          places.length > 1 && h.button.class("btn primary").on("click", AppMessage.OpenedPlace({ id: places[0]!.id })).children(`${places.length} on the map`),
          e.type === "collectible" && categoryById.has(e.id.replace(/^collectible:/, "")) &&
            h.button.class("btn ghost").on("click", AppMessage.StartedHunt({ category: e.id.replace(/^collectible:/, "") })).children("Hunt"),
          Chapter([detail])
        ),
        e.summary && h.p.class("px-4 text-[15px] leading-relaxed text-slate-200").children(e.summary),
        Facts([detail]),
        Linked([detail], []),
        places.length > 0 &&
          h.section.children(
            GroupTitle("On the map", "#f9a8d4", places.length > 8 ? `${places.length}` : undefined),
            h.ul.class("px-1").children(
              places.slice(0, 8).map((p) =>
                h.li.key(p.id).children(
                  h.button.class("row group w-full").on("click", AppMessage.OpenedPlace({ id: p.id })).children(
                    h.span.class("pin-dot"),
                    h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100").children(p.name),
                    model.me && h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(fmtDistance(distance(p, model.me)))
                  )
                )
              )
            )
          ),
        h.p.class("px-4 text-[11px] text-slate-500").children(
          `${detail.citations.map((c) => c.name).join(", ")}${detail.citations.length ? " · " : ""}`,
          h.a.class("underline decoration-slate-600 hover:text-slate-300").attr("href", e.url).children("Page")
        )
      )
    }

    const collectibleSets = (catalog?.categories ?? [])
      .filter((c) => c.collectible && c.layer === "collectibles")
      .map((c) => ({ c, found: foundIn(model.found, c.id) }))
      .sort((a, b) => (b.found > 0 ? 1 : 0) - (a.found > 0 ? 1 : 0) || totalOf(b.c) - totalOf(a.c))

    const HuntShelf = () =>
      collectibleSets.length > 0 &&
      h.section.children(
        GroupTitle("Hunt", "#fcd34d", `${model.found.length} found`),
        h.div.class("shelf").children(
          collectibleSets.map(({ c, found }) => {
            const color = layerById.get(c.layer)?.color ?? "#f5b942"
            return h.button.key(c.id).class("hunt-set").on("click", AppMessage.StartedHunt({ category: c.id })).children(
              h.span.class("relative grid place-items-center").children(ring(found, totalOf(c), color, 44), blip(c.id, c.layer, color, "absolute")),
              h.span.class("line-clamp-2 text-[13px] leading-tight text-slate-100").children(c.name),
              h.span.class("text-xs tabular-nums text-slate-400").children(`${found}/${totalOf(c)}`)
            )
          })
        )
      )

    const LayerList = () =>
      h.section.children(
        GroupTitle("On the map", "#94a3b8"),
        h.ul.class("grid grid-cols-2 gap-1 px-2").children(
          layers.map((layer) => {
            const count = catalog?.categories.filter((c) => c.layer === layer.id).reduce((n, c) => n + c.count, 0) ?? 0
            const visible = isVisible(layer)
            return h.li.key(layer.id).children(
              h.button
                .class(`layer ${visible ? "on" : ""}`)
                .attr("aria-pressed", visible ? "true" : "false")
                .attr("title", layer.description)
                .attr("style", `--accent:${layer.color}`)
                .on("click", AppMessage.ToggledLayer({ id: layer.id }))
                .children(
                  h.span.class(`blip ${visible ? "" : "grayscale"}`).attr("style", blipStyle("", layer.id, layer.color)),
                  h.span.class("min-w-0 flex-1 leading-tight").children(layer.name),
                  h.span.class("tabular-nums text-slate-500").children(count.toLocaleString())
                )
            )
          })
        )
      )

    const HuntPanel = (category: Category) => {
      const color = layerById.get(category.layer)?.color ?? "#f5b942"
      const found = foundIn(model.found, category.id)
      const total = totalOf(category)
      const me = model.me
      const target = model.huntTarget ? model.huntHits.find((hit) => hit.place.id === model.huntTarget) : undefined
      const open = [...huntOpen].sort((a, b) => (me ? distance(a.place.position, me) - distance(b.place.position, me) : 0))
      const done = model.huntHits.filter((hit) => isFound(model.found, hit.place.id))
      return h.article.class("rise flex flex-col gap-4 pb-2").attr("style", `--accent:${color}`).children(
        h.header.class("card-head").children(
          h.span.class("relative grid place-items-center").children(ring(found, total, color, 56), blip(category.id, category.layer, color, "absolute big")),
          h.div.class("min-w-0 flex-1").children(
            h.h2.class("text-[22px] font-semibold leading-tight tracking-[-0.01em] text-white").children(category.name),
            h.p.class("text-[15px] tabular-nums").attr("style", `color:${color}`).children(`${found} of ${total}`)
          ),
          h.button.class("close").attr("aria-label", "Stop hunting").on("click", AppMessage.EndedHunt())
        ),
        !(target && model.route) && open.length > 0 &&
            h.button.class("btn primary mx-4 justify-center").on("click", AppMessage.PressedNearest()).children(
              me && open[0] ? `Nearest: ${open[0].place.name}, ${fmtDistance(distance(open[0].place.position, me))}` : "Route to the nearest"
            ),
        model.huntHits.length === 0 ? Skeleton() : h.ul.class("px-1").children(open.slice(0, 60).map((hit) => HitRow(hit, { check: true }))),
        done.length > 0 &&
          h.section.class("opacity-60").children(
            GroupTitle("Found", "#6ee7b7", `${done.length}`),
            h.ul.class("px-1").children(done.map((hit) => HitRow(hit, { check: true })))
          )
      )
    }


    /** The collectible being routed to in a hunt: on top of the sheet, so it shows at peek over the map. */
    const HuntTarget = () => {
      if (!huntCategory || !model.huntTarget || !model.route || model.place) return false
      const target = model.huntHits.find((hit) => hit.place.id === model.huntTarget)
      if (!target) return false
      const color = layerById.get(huntCategory.layer)?.color ?? "#f5b942"
      return h.div.class("target rise mx-3 mb-2").attr("style", `--accent:${color}`).children(
        blip(target.place.category, target.layer, color),
        h.button.class("min-w-0 flex-1 text-left").on("click", AppMessage.OpenedPlace({ id: target.place.id })).children(
          h.span.class("block truncate text-[15px] font-medium text-white").children(target.place.name),
          h.span.class("block text-xs tabular-nums text-pink-200").children(`${fmtDistance(model.route.distance)}, ~${fmtTime(model.route.seconds)}`)
        ),
        h.button.class("btn found").on("click", AppMessage.ToggledFound({ id: target.place.id, category: target.place.category })).children("Found")
      )
    }

    const RoutePanel = (route: Route) =>
      h.section.class("rise route mx-3").children(
        h.div.class("flex items-center justify-between gap-3").children(
          h.p.class("text-[15px] font-semibold text-pink-100 tabular-nums").children(`${fmtDistance(route.distance)}, ~${fmtTime(route.seconds)}`),
          h.button.class("btn ghost small").on("click", AppMessage.ClearedRoute()).children("End")
        ),
        h.ol.class("mt-2 flex flex-col gap-1 text-[13px] text-slate-300").children(route.steps.slice(0, 6).map((s, i) => h.li.key(String(i)).children(s)))
      )

    const showingResults = model.searching || model.search !== null || model.suggest !== null
    const chips = model.me ? [{ label: "near me", query: "near me" }, ...CHIPS] : CHIPS
    const hint = CHIPS[model.hint % CHIPS.length]!

    const Chips = () =>
      h.div.class("chip-row").children(
        chips.map((chip) =>
          h.button
            .key(chip.label)
            .class(`chip ${model.query === chip.query ? "on" : ""}`)
            .attr("type", "button")
            .on("click", AppMessage.PickedChip({ query: chip.query }))
            .children(h.span.children(chip.label))
        )
      )

    const body = model.place
      ? PlaceCard(model.place)
      : model.entity
      ? EntityCard(model.entity)
      : showingResults
      ? Results()
      : huntCategory
      ? HuntPanel(huntCategory)
      : h.div.class("flex flex-col gap-5").children(HuntShelf(), LayerList())

    return h.div.class("relative h-dvh w-full overflow-hidden text-slate-200").children(
      h.div.class("absolute inset-0").children(h.div.class("h-full w-full").onMount(
        AttachMap({
          layers: layers.map((l) => ({ id: l.id, visible: isVisible(l) })),
          dim: uniqueMarkers.length > 0 || model.route !== null,
          markers: uniqueMarkers,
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
        .class(`hud-btn absolute right-3 top-[max(12px,env(safe-area-inset-top))] z-[5] ${model.view3d ? "on" : ""}`)
        .attr("type", "button")
        .attr("aria-pressed", model.view3d ? "true" : "false")
        .attr("aria-label", model.view3d ? "Flat map" : "Tilt into 3D")
        .on("click", AppMessage.Toggled3D())
        .children(model.view3d ? "2D" : "3D"),
      huntCategory && !model.view3d &&
        h.button
          .class("hud-pill absolute left-3 top-[max(12px,env(safe-area-inset-top))] z-[5] sm:left-[424px]")
          .attr("style", `--accent:${layerById.get(huntCategory.layer)?.color ?? "#f5b942"}`)
          .on("click", AppMessage.ShowedHunt())
          .children(
            ring(foundIn(model.found, huntCategory.id), totalOf(huntCategory), layerById.get(huntCategory.layer)?.color ?? "#f5b942", 26),
            h.span.class("max-w-[44vw] truncate").children(huntCategory.name),
            h.span.class("tabular-nums text-slate-300").children(`${foundIn(model.found, huntCategory.id)}/${totalOf(huntCategory)}`)
          ),
      model.pickingMe &&
        h.div.class("rise hud-pill pointer-events-none absolute left-1/2 top-[max(12px,env(safe-area-inset-top))] z-[6] -translate-x-1/2 whitespace-nowrap sm:left-[calc(50%+210px)]")
          .attr("style", "--accent:#38bdf8")
          .children(h.span.class("pulse"), "Tap where you are"),
      h.aside
        .class("sheet")
        .attr("data-snap", model.sheet)
        .attr("aria-label", "Search and places")
        .onMount(AttachSheet({ snap: model.sheet }).pipe(Mount.map((snap) => AppMessage.SnappedSheet({ snap }))))
        .children(
          h.div.attr("data-sheet-peek", "").children(
            // The grab handle: phones only. Tap to raise or lower; drag anywhere on the sheet.
            h.button
              .class("handle sm:hidden")
              .attr("aria-label", model.sheet === "peek" ? "Show the list" : "Show the map")
              .attr("aria-expanded", model.sheet === "peek" ? "false" : "true")
              .on("click", AppMessage.ToggledSheet())
              .children(h.span),
            HuntTarget(),
            h.header.class("px-3 pb-3 sm:pt-3").children(
              h.div.class("mb-3 hidden items-center justify-between px-1 sm:flex").children(
                h.h1.class("wordmark").children(h.span.class("mark"), "Leonida Atlas"),
                h.nav.class("flex gap-3 text-xs text-slate-500").children(
                  h.a.class("hover:text-white").attr("href", "/api/docs").children("API"),
                  h.a.class("hover:text-white").attr("href", "/llms.txt").children("MCP"),
                  h.a.class("hover:text-white").attr("href", "/about").children("About")
                )
              ),
              h.form.class("flex gap-2").on("submit", AppMessage.SubmittedQuery()).children(
                h.div.class("cmd relative min-w-0 flex-1").children(
                  h.input
                    .attr("id", "atlas-search")
                    .attr("type", "search")
                    .attr("enterkeyhint", "search")
                    .attr("autocomplete", "off")
                    .attr("placeholder", `Try “${hint.label}”`)
                    .attr("aria-label", "Search places, or say what you want to do")
                    .value(model.query)
                    .on("input", ({ value }) => AppMessage.TypedQuery({ query: value })),
                  model.query === ""
                    ? h.kbd.class("pointer-events-none absolute right-3 top-1/2 hidden -translate-y-1/2 rounded border border-white/15 px-1.5 text-[11px] text-slate-500 sm:block").children("/")
                    : h.button.class("clear").attr("type", "button").attr("aria-label", "Clear").on("click", AppMessage.ClearedQuery())
                ),
                h.button
                  .class(`me-btn ${model.pickingMe ? "on" : model.me ? "set" : ""}`)
                  .attr("type", "button")
                  .attr("style", `background-image:${PIN_ICON}`)
                  .attr("aria-label", model.me ? "Move your position" : "Set your position")
                  .attr("aria-pressed", model.pickingMe ? "true" : "false")
                  .on("click", AppMessage.ToggledPickMe())
              ),
              !model.place && !model.entity && (showingResults || !huntCategory) && Chips(),
              model.error && h.p.class("mt-2 px-1 text-xs text-rose-300").attr("role", "alert").children(model.error)
            )
          ),
          h.div.class("sheet-body").attr("data-sheet-scroll", "").children(
            model.route && !(model.hunt && model.huntTarget && !model.place) && RoutePanel(model.route),
            body,
            h.footer.class("mt-auto px-4 pt-6 text-[11px] leading-relaxed text-slate-500").children(
              h.p.class("hidden sm:block").children(
                h.kbd.class("rounded border border-white/10 px-1").children("/"), " search  ",
                h.kbd.class("rounded border border-white/10 px-1").children("esc"), " back"
              ),
              h.p.children("Data: GTAVIMap · gtadb.org (CC BY 4.0) · DurtyFree · gta6help. Fan project, not affiliated with Rockstar Games.")
            )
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
