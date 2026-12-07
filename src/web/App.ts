import { Duration, Effect, Layer, Schema, Stream } from "effect"
import { AsyncResult } from "effect/reactivity"
import { Command, Mount, Subscription, UiSchema } from "effect/ui"
import { Html, HtmlSubscription } from "effect/ui/html"
import type { Category, Layer as AtlasLayer } from "../domain/Atlas.ts"
import { EntityDetail, EntityPage, type Verification } from "../domain/Knowledge.ts"
import { PlannerResult } from "../domain/Planner.ts"
import { PlaceDetail, PlaceHit, Route, SearchResult, SuggestResult } from "../domain/Queries.ts"
import { FindEntities, GetEntity, GetPlace, LoadCatalog, Nearby, Plan, PlanRoute, Search, Suggest } from "./Client.ts"
import { chapterOf, entityIdsFor, linkedEntities, mergedFacts, placesOf, STATUS_COLOR, STATUS_NAME, TYPE_NAME } from "./Entities.ts"
import { find as findLocal } from "./Find.ts"
import { buzz, HAPTIC } from "./haptics.ts"
import { blipDataUrl, glyphFor } from "./icons.ts"
import { CENTRE, HuntBundle, huntQuery, measuredFrom, PLAN_LIMIT, PlanBundle, PREVIEWS, RANKING_QUERY, RankingBundle } from "./IntentData.ts"
import { candidateValue, INTENT_TITLE, intentFor, PLAN_SECTION, RATING_KEYS, ratingsOf, scoreRow, uniqueByName, vehicleRow } from "./Intents.ts"
import { AttachLanding, type LandingEvent } from "./Landing.ts"
import { AttachMap, type MapEvent } from "./Map.ts"
import { fetchJson, findIndex, intentUrl } from "./Prefetch.ts"
import { AttachSheet, Snap } from "./Sheet.ts"
import { CHIPS, DEEP_PARAMS, FLAMINGOS, iconMask, INTENTS, type IntentId } from "./shell.ts"
import { AttachEdgeSwipe, AttachSwipe } from "./Swipe.ts"


const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
type Xy = { readonly x: number; readonly y: number }
const FOUND_KEY = "leonida-atlas:found:v2"
const ME_KEY = "leonida-atlas:me"
const CHAPTER_KEY = "leonida-atlas:chapter"
const RECENT_KEY = "leonida-atlas:recent"
/** How many recent searches are kept and offered. */
const RECENT_MAX = 6

/** Found collectibles are stored as `category|id`, so progress can be counted per category. */
const foundEntry = (category: string, id: string) => `${category}|${id}`
const isFound = (found: ReadonlyArray<string>, id: string) => found.some((f) => f.endsWith(`|${id}`))
const foundIn = (found: ReadonlyArray<string>, category: string) => found.filter((f) => f.startsWith(`${category}|`)).length
const foundIds = (found: ReadonlyArray<string>) => found.map((f) => f.slice(f.indexOf("|") + 1))

const NEAR_ME = /\s*\bnear me\b\s*/i

/** What the address bar asks for: a place, a search or an intent opens the map straight away. */
const linkFromUrl = () => {
  try {
    const params = new URL(globalThis.location.href).searchParams
    return {
      place: params.get("place"),
      query: params.get("q"),
      intent: params.get("intent"),
      chapter: Number(params.get("chapter")),
      deep: DEEP_PARAMS.some((key) => params.has(key))
    }
  } catch {
    return { place: null, query: null, intent: null, chapter: Number.NaN, deep: false }
  }
}

/** The intents that list results in the sheet (the flamingo hunt and the map have their own views). */
const ListIntent = Schema.Literals(["cars", "scores", "plan"])
type ListIntent = typeof ListIntent.Type
const INTENT_IDS: ReadonlyArray<string> = ["cars", "scores", "flamingos", "plan", "map"]
const asIntent = (value: string | null): IntentId | "map" | null => (value && INTENT_IDS.includes(value) ? (value as IntentId | "map") : null)
const intentColor = (id: string) => INTENTS.find((i) => i.id === id)?.color ?? "#ff5a9e"

/** What the instant search found (Find.ts), as the model keeps it. */
const Found = Schema.Struct({
  query: Schema.String,
  intent: Schema.NullOr(Schema.Literals(["cars", "scores", "flamingos", "plan"])),
  places: Schema.Array(Schema.Struct({
    id: Schema.String,
    name: Schema.String,
    category: Schema.String,
    categoryName: Schema.String,
    layer: Schema.String,
    color: Schema.String,
    area: Schema.NullOr(Schema.String),
    x: Schema.Finite,
    y: Schema.Finite,
    count: Schema.Finite
  })),
  things: Schema.Array(Schema.Struct({ id: Schema.String, name: Schema.String, type: Schema.String, chapter: Schema.NullOr(Schema.Finite) })),
  categories: Schema.Array(Schema.Struct({ id: Schema.String, name: Schema.String, layer: Schema.String, color: Schema.String, count: Schema.Finite }))
})
type Found = typeof Found.Type

const AppMessage = UiSchema.TaggedEnum({
  TypedQuery: { query: Schema.String },
  SubmittedQuery: {},
  PickedChip: { query: Schema.String },
  RotatedHint: {},
  ClearedQuery: {},
  PressedFocusSearch: {},
  PressedEscape: {},
  // `asked` is what was in the box when the search went out; a later keystroke makes the answer stale.
  ReceivedSearch: { asked: Schema.String, result: SearchResult },
  ReceivedSuggest: { asked: Schema.String, result: SuggestResult },
  ReceivedThings: { asked: Schema.String, page: EntityPage },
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
  PickedIntent: { intent: Schema.String },
  SearchedLanding: { query: Schema.String },
  OpenedLanding: {},
  PoppedHistory: { map: Schema.Boolean },
  ReceivedIntent: { intent: ListIntent, page: EntityPage },
  ReceivedPreview: { intent: ListIntent, detail: EntityDetail },
  PickedChapter: { chapter: Schema.Finite },
  ReceivedPlan: { chapter: Schema.Finite, plan: PlannerResult },
  ReceivedLocal: { result: Found },
  TypedLanding: { query: Schema.String },
  ReceivedIntentBundle: { intent: ListIntent, page: EntityPage, previews: Schema.Array(EntityDetail) },
  MissedIntentBundle: { intent: Schema.String, chapter: Schema.Finite },
  ReceivedRoutePreview: { x: Schema.Finite, y: Schema.Finite, route: Route },
  PressedShare: { title: Schema.String, url: Schema.String },
  Shared: { how: Schema.Literals(["shared", "copied", "cancelled", "failed"]) },
  DismissedToast: {},
  SwipedCard: {},
  SwipedBack: {}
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

const fromLanding = (event: LandingEvent): AppMessage =>
  event._tag === "Intent" ? AppMessage.PickedIntent({ intent: event.intent })
  : event._tag === "Typed" ? AppMessage.TypedLanding({ query: event.query })
  : AppMessage.SearchedLanding({ query: event.query })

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
  Nearby.make({ query: huntQuery(category, from) }).pipe(Command.match({
    onSuccess: (hits) => AppMessage.ReceivedHunt({ category, hits, go }),
    onFailure: failed
  }))

/** A route to a place, fetched when its card opens so the Route button can say how long it takes. */
const previewRoute = (from: Xy, to: Xy) =>
  PlanRoute.make({ query: { fromX: from.x, fromY: from.y, toX: to.x, toY: to.y } }).pipe(Command.match({
    onSuccess: (route) => AppMessage.ReceivedRoutePreview({ x: to.x, y: to.y, route }),
    onFailure: () => AppMessage.Ignored()
  }))

/** A search the player ran, first in the list of recent ones. */
const withRecent = (recent: ReadonlyArray<string>, query: string) => {
  const q = query.trim()
  if (q === "") return recent
  return [q, ...recent.filter((r) => r.toLowerCase() !== q.toLowerCase())].slice(0, RECENT_MAX)
}

/** Remembers a search when the player acts on it (Enter, or opening one of its results). */
const rememberSearch = (model: { readonly recent: ReadonlyArray<string> }, query: string) => {
  const recent = withRecent(model.recent, query)
  return { recent, store: StoreRecent.make({ recent }).pipe(Command.asNoop) }
}

/** Where the sheet goes when the handle is tapped. */
/** Whether there is a step to go back to (what an edge swipe or Escape would undo). */
const canGoBack = (m: AppModel) =>
  m.pickingMe || !!(m.place || m.entity || m.search || m.suggest || m.searching || m.intent || m.local || m.route || m.hunt)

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
    /** Which example the search box suggests right now. */
    hint: Schema.Finite,
    /** The landing is up (over the map). */
    landing: Schema.Boolean,
    /** The map has started: from the first time the landing gives way, so the landing alone stays light. */
    mapOn: Schema.Boolean,
    /** A ranked intent in the sheet, its page, and the leaders in full (their places light the map). */
    intent: Schema.NullOr(ListIntent),
    intentPage: Schema.NullOr(EntityPage),
    previews: Schema.Array(EntityDetail),
    plan: Schema.NullOr(PlannerResult),
    /** The story chapter the player says they are in, for the planner. */
    chapter: Schema.Finite,
    /** Instant results for what is being typed, from the local index. */
    local: Schema.NullOr(Found),
    /** Searches the player ran, newest first. */
    recent: Schema.Array(Schema.String),
    /** The route to the open place, fetched ahead so its button shows the time. */
    routePreview: Schema.NullOr(Schema.Struct({ x: Schema.Finite, y: Schema.Finite, route: Route })),
    /** A short confirmation ("Link copied"). */
    toast: Schema.NullOr(Schema.String)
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
    local: null,
    intent: null,
    intentPage: null,
    previews: [],
    plan: null,
    sheet: "half"
  }
  const point = near(me)
  const sync = SyncUrl.make({ place: null }).pipe(Command.asNoop)
  if (q === "" && me) {
    // "near me" on its own: what's around.
    const around = Nearby.make({ query: { x: me.x, y: me.y, radius: 600, limit: 40 } }).pipe(Command.match({
      onSuccess: (hits) => AppMessage.ReceivedSearch({ asked: raw, result: { query: raw, total: hits.length, hits, categories: [], regions: [] } }),
      onFailure: failed
    }))
    return { fields, commands: [sync, around] }
  }
  return {
    fields,
    commands: [
      sync,
      Suggest.make({ query: { goal: q, limit: 4, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSuggest({ asked: raw, result }), onFailure: failed })),
      Search.make({ query: { q, limit: 30, ...point } }).pipe(Command.match({ onSuccess: (result) => AppMessage.ReceivedSearch({ asked: raw, result }), onFailure: failed })),
      FindEntities.make({ query: { q, limit: 6 } }).pipe(Command.match({ onSuccess: (page) => AppMessage.ReceivedThings({ asked: raw, page }), onFailure: () => AppMessage.Ignored() }))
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

const loadPlan = (chapter: number) =>
  Plan.make({ query: { goal: "chapter-plan", chapter, limit: PLAN_LIMIT } }).pipe(Command.match({
    onSuccess: (plan) => AppMessage.ReceivedPlan({ chapter, plan }),
    onFailure: failed
  }))

/** An intent's answer from its precomputed bundle; a miss falls back to the API. */
const loadIntent = (intent: IntentId, model: { readonly chapter: number; readonly me: Xy | null }, chapter = model.chapter) =>
  LoadIntent.make({ intent, chapter, from: model.me })

const loadRanking = (intent: "cars" | "scores") =>
  FindEntities.make({ query: RANKING_QUERY[intent] }).pipe(
    Command.match({ onSuccess: (page) => AppMessage.ReceivedIntent({ intent, page }), onFailure: failed })
  )

const loadPreview = (intent: ListIntent, id: string) =>
  GetEntity.make({ params: { id } }).pipe(Command.match({
    onSuccess: (detail) => AppMessage.ReceivedPreview({ intent, detail }),
    onFailure: () => AppMessage.Ignored()
  }))

/** Fields that clear whatever the sheet showed, for a new intent. */
const cleared: Partial<AppModel> = {
  place: null,
  placeEntities: [],
  entity: null,
  search: null,
  suggest: null,
  things: null,
  local: null,
  searching: false,
  error: null,
  nearMe: false,
  intentPage: null,
  previews: [],
  plan: null
}

/**
 * What an intent needs: a ranking (cars, scores), the planner, the flamingo
 * hunt, or just the map. Leaving the landing for the map is part of it.
 */
const intentPlan = (model: AppModel, intent: IntentId | "map") => {
  const sync = SyncUrl.make({ place: null }).pipe(Command.asNoop)
  switch (intent) {
    case "map":
      // A clean map: whatever the last visit left open would read as a stale answer.
      return { fields: { ...cleared, landing: false, intent: null, query: "", hunt: null, huntHits: [], huntTarget: null, route: null, sheet: "peek" } satisfies Partial<AppModel>, commands: [sync] }
    case "flamingos":
      return {
        fields: { ...cleared, landing: false, intent: null, query: "", hunt: FLAMINGOS.category, huntHits: [], huntTarget: null, route: null, sheet: "half" } satisfies Partial<AppModel>,
        commands: [sync, loadIntent("flamingos", model)]
      }
    case "plan":
      return {
        fields: { ...cleared, landing: false, intent: "plan", query: INTENT_TITLE.plan, sheet: "half" } satisfies Partial<AppModel>,
        commands: [sync, loadIntent("plan", model)]
      }
    default:
      return {
        fields: { ...cleared, landing: false, intent, query: INTENT_TITLE[intent], sheet: "half" } satisfies Partial<AppModel>,
        commands: [sync, loadIntent(intent, model)]
      }
  }
}

/** Typed words: an intent when they name one ("fast car"), otherwise a search. */
const queryPlan = (model: AppModel, raw: string) => {
  const intent = intentFor(raw)
  if (intent) return intentPlan(model, intent)
  const plan = searchPlan(raw, model.me)
  return plan
    ? { fields: { ...plan.fields, landing: false }, commands: plan.commands }
    : { fields: { query: raw, pickingMe: true, pendingQuery: raw, sheet: "peek", landing: false } satisfies Partial<AppModel>, commands: [] }
}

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
      hint: 0,
      landing: true,
      mapOn: false,
      intent: null,
      intentPage: null,
      previews: [],
      plan: null,
      chapter: readStored<number>(CHAPTER_KEY, 1),
      local: null,
      recent: readStored<Array<string>>(RECENT_KEY, []).filter((r) => typeof r === "string").slice(0, RECENT_MAX),
      routePreview: null,
      toast: null
    })
    const link = linkFromUrl()
    const sync = SyncUrl.make({ place: link.place }).pipe(Command.asNoop)
    const intent = asIntent(link.intent)
    // A shared plan carries its chapter (`?intent=plan&chapter=3`).
    const chapter = Number.isInteger(link.chapter) && link.chapter >= 1 && link.chapter <= 5 ? link.chapter : null
    const base = chapter !== null ? start.evolve({ chapter }).run(StoreChapter.make({ chapter }).pipe(Command.asNoop)) : start
    const opened = link.place ? base.evolve({ landing: false }).run(getPlace(link.place))
      : intent ? base.evolve(intentPlan(base.model, intent).fields).run(...intentPlan(base.model, intent).commands)
      : link.query ? base.evolve(queryPlan(base.model, link.query).fields).run(...queryPlan(base.model, link.query).commands)
      : base.evolve({ landing: !link.deep })
    return opened.evolve({ mapOn: !opened.model.landing }).run(sync)
  },
  update: {
      // Every keystroke searches the local index; what the sheet showed gives way to the results.
      TypedQuery: ($, { query }) => {
        if (query.trim() === "") return $.evolve({ query, local: null, search: null, suggest: null, things: null, searching: false })
        const showing = $.model.place !== null || $.model.entity !== null || $.model.intent !== null
        return $.evolve({ query, search: null, suggest: null, things: null, searching: false, intent: null, intentPage: null, previews: [], plan: null, place: null, placeEntities: [], entity: null, error: null })
          .run(LocalFind.make({ query }), ...(showing ? [SyncUrl.make({ place: null }).pipe(Command.asNoop)] : []))
      },
      TypedLanding: ($, { query }) =>
        $.evolve({ ...cleared, landing: false, mapOn: true, intent: null, query, sheet: "full" })
          .run(LocalFind.make({ query }), SyncUrl.make({ place: null }).pipe(Command.asNoop), SyncHistory.make({ map: true }).pipe(Command.asNoop)),
      ReceivedLocal: ($, { result }) => ($.model.query === result.query ? $.evolve({ local: result }) : $),
      SubmittedQuery: ($) => {
        const q = $.model.query.trim()
        if (q === "") return $.evolve({ search: null, suggest: null, things: null, searching: false })
        // Enter again on the same words opens the top result.
        const first = $.model.suggest?.options[0]?.places[0] ?? $.model.search?.hits[0]
        if (first && $.model.search && ($.model.search.query === q || $.model.search.query === q.replace(NEAR_ME, " ").trim())) {
          return $.run(getPlace(first.place.id))
        }
        const plan = queryPlan($.model, q)
        const remembered = rememberSearch($.model, q)
        return $.evolve({ ...plan.fields, recent: remembered.recent }).run(...plan.commands, remembered.store)
      },
      PickedChip: ($, { query }) => {
        const plan = queryPlan($.model, query)
        return $.evolve(plan.fields).run(...plan.commands)
      },
      PickedIntent: ($, { intent }) => {
        const id = asIntent(intent)
        if (!id) return $
        const plan = intentPlan($.model, id)
        return $.evolve({ ...plan.fields, mapOn: true }).run(...plan.commands, SyncHistory.make({ map: true }).pipe(Command.asNoop))
      },
      SearchedLanding: ($, { query }) => {
        const plan = queryPlan($.model, query)
        const remembered = rememberSearch($.model, query)
        return $.evolve({ ...plan.fields, mapOn: true, recent: remembered.recent }).run(...plan.commands, remembered.store, SyncHistory.make({ map: true }).pipe(Command.asNoop))
      },
      OpenedLanding: ($) => $.evolve({ landing: true }).run(SyncHistory.make({ map: false }).pipe(Command.asNoop)),
      PoppedHistory: ($, { map }) => ($.model.landing === !map ? $ : $.evolve({ landing: !map, mapOn: true })),
      ReceivedIntent: ($, { intent, page }) => {
        if ($.model.intent !== intent || intent === "plan") return $
        const ids = page.items.slice(0, PREVIEWS[intent]).map((e) => e.id)
        return $.evolve({ intentPage: page, previews: [] }).run(...ids.map((id) => loadPreview(intent, id)))
      },
      ReceivedPreview: ($, { intent, detail }) =>
        $.model.intent === intent && !$.model.previews.some((d) => d.entity.id === detail.entity.id)
          ? $.evolve({ previews: (list) => [...list, detail] })
          : $,
      ReceivedIntentBundle: ($, { intent, page, previews }) => ($.model.intent === intent ? $.evolve({ intentPage: page, previews }) : $),
      // No bundle in this build, or it didn't load: ask the API as before.
      MissedIntentBundle: ($, { intent, chapter }) =>
        (intent === "cars" || intent === "scores") && $.model.intent === intent ? $.run(loadRanking(intent))
        : intent === "plan" && $.model.intent === "plan" && $.model.chapter === chapter ? $.run(loadPlan(chapter))
        : intent === "flamingos" && $.model.hunt === FLAMINGOS.category ? $.run(loadHunt(FLAMINGOS.category, $.model.me ?? CENTRE, false))
        : $,
      PickedChapter: ($, { chapter }) =>
        $.evolve({ chapter, plan: $.model.chapter === chapter ? $.model.plan : null })
          .run(StoreChapter.make({ chapter }).pipe(Command.asNoop), ...($.model.intent === "plan" ? [loadIntent("plan", $.model, chapter)] : [])),
      ReceivedPlan: ($, { chapter, plan }) => ($.model.intent === "plan" && $.model.chapter === chapter ? $.evolve({ plan }) : $),
      RotatedHint: ($) => $.evolve({ hint: (i) => i + 1 }),
      ClearedQuery: ($) => $.evolve({ query: "", search: null, suggest: null, things: null, local: null, error: null, searching: false, nearMe: false, intent: null, intentPage: null, previews: [], plan: null }),
      PressedFocusSearch: ($) => $.run(FocusSearch.make({}).pipe(Command.asNoop)),
      PressedEscape: ($) =>
        $.model.pickingMe ? $.evolve({ pickingMe: false, routeTo: null, pendingQuery: null, nearestAfterPick: false })
        : $.model.place ? $.evolve({ place: null, placeEntities: [] }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        : $.model.entity ? $.evolve({ entity: null })
        : $.model.search || $.model.suggest || $.model.searching || $.model.intent || $.model.local ? $.evolve({ query: "", search: null, suggest: null, things: null, local: null, searching: false, nearMe: false, intent: null, intentPage: null, previews: [], plan: null })
        : $.model.route ? $.evolve({ route: null, huntTarget: null })
        : $.model.hunt ? $.evolve({ hunt: null, huntHits: [], huntTarget: null })
        : $.evolve({ sheet: "peek" }),
      // An edge swipe goes back a step, like Escape, but never past the start.
      SwipedBack: ($) =>
        $.model.pickingMe ? $.evolve({ pickingMe: false, routeTo: null, pendingQuery: null, nearestAfterPick: false })
        : $.model.place ? $.evolve({ place: null, placeEntities: [] }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        : $.model.entity ? $.evolve({ entity: null })
        : $.model.search || $.model.suggest || $.model.searching || $.model.intent || $.model.local ? $.evolve({ query: "", search: null, suggest: null, things: null, local: null, searching: false, nearMe: false, intent: null, intentPage: null, previews: [], plan: null })
        : $.model.route ? $.evolve({ route: null, huntTarget: null })
        : $.model.hunt ? $.evolve({ hunt: null, huntHits: [], huntTarget: null })
        : $,
      ReceivedSearch: ($, { asked, result }) => {
        if ($.model.query !== asked) return $
        const me = $.model.me
        const hits = $.model.nearMe && me ? [...result.hits].sort((a, b) => distance(a.place.position, me) - distance(b.place.position, me)) : result.hits
        return $.evolve({ search: { ...result, hits }, searching: false })
      },
      ReceivedSuggest: ($, { asked, result }) => ($.model.query === asked ? $.evolve({ suggest: result }) : $),
      ReceivedThings: ($, { asked, page }) => ($.model.query === asked ? $.evolve({ things: page }) : $),
      FailedRequest: ($, { reason }) => $.evolve({ error: `Couldn't reach the atlas (${reason}). Try again.`, searching: false }),
      Ignored: ($) => $,
      OpenedPlace: ($, { id }) => {
        // Opening an instant result is acting on that search: it joins the recent ones.
        if (!$.model.local || $.model.local.query !== $.model.query) return $.run(getPlace(id))
        const remembered = rememberSearch($.model, $.model.query)
        return $.evolve({ recent: remembered.recent }).run(getPlace(id), remembered.store)
      },
      ReceivedPlace: ($, { detail }) => {
        const id = detail.hit.place.id
        const at = detail.hit.place.position
        const next = $.evolve({ place: detail, placeEntities: [], routePreview: null, sheet: $.model.sheet === "full" ? "full" : "half" })
          .run(
            SyncUrl.make({ place: id }).pipe(Command.asNoop),
            ...entityIdsFor(detail).map((entityId) => placeEntity(id, entityId)),
            ...($.model.me ? [previewRoute($.model.me, { x: at.x, y: at.y })] : [])
          )
        return $.model.sheet === "peek" ? next : next.viewTransition(["card"])
      },
      ReceivedRoutePreview: ($, { x, y, route }) => {
        const at = $.model.place?.hit.place.position
        return at && at.x === x && at.y === y ? $.evolve({ routePreview: { x, y, route } }) : $
      },
      ReceivedPlaceEntity: ($, { place, detail }) =>
        $.model.place?.hit.place.id === place && !$.model.placeEntities.some((e) => e.entity.id === detail.entity.id)
          ? $.evolve({ placeEntities: (list) => [...list, detail] })
          : $,
      ClosedPlace: ($) => {
        const next = $.evolve({ place: null, placeEntities: [], routePreview: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        return $.model.sheet === "peek" ? next : next.viewTransition(["card-back"])
      },
      OpenedEntity: ($, { id }) => {
        const remembered = $.model.local && $.model.local.query === $.model.query ? rememberSearch($.model, $.model.query) : null
        const after = remembered ? $.evolve({ recent: remembered.recent }).run(remembered.store) : $
        // A ranking's leaders are already loaded: their card opens at once.
        const known = $.model.previews.find((d) => d.entity.id === id)
        if (!known) return after.run(getEntity(id))
        const next = after.evolve({ entity: known, place: null, placeEntities: [], sheet: $.model.sheet === "full" ? "full" : "half" })
        return $.model.sheet === "peek" ? next : next.viewTransition(["card"])
      },
      ReceivedEntity: ($, { detail }) => {
        const next = $.evolve({ entity: detail, place: null, placeEntities: [], sheet: $.model.sheet === "full" ? "full" : "half" }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        return $.model.sheet === "peek" ? next : next.viewTransition(["card"])
      },
      ClosedEntity: ($) => ($.model.sheet === "peek" ? $.evolve({ entity: null }) : $.evolve({ entity: null }).viewTransition(["card-back"])),
      SwipedCard: ($) =>
        $.model.place ? $.evolve({ place: null, placeEntities: [], routePreview: null }).run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
        : $.model.entity ? $.evolve({ entity: null })
        : $,
      PressedShare: ($, { title, url }) => $.run(Share.make({ title, url })),
      Shared: ($, { how }) =>
        how === "copied" ? $.evolve({ toast: "Link copied" }).run(DismissToast.make({}))
        : how === "failed" ? $.evolve({ toast: "Couldn't share from this browser. Copy the address instead." }).run(DismissToast.make({}))
        : $,
      DismissedToast: ($) => $.evolve({ toast: null }),
      SnappedSheet: ($, { snap }) => $.evolve({ sheet: snap }),
      ToggledSheet: ($) => $.evolve({ sheet: nextSnap }),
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
      RequestedRoute: ($, { x, y }) => {
        // No position yet: ask for it on the map, then route.
        if (!$.model.me) return $.evolve({ pickingMe: true, routeTo: { x, y }, sheet: "peek" })
        // Already fetched with the card: draw it at once.
        const ready = $.model.routePreview
        if (ready && ready.x === x && ready.y === y) return $.evolve({ route: ready.route, sheet: $.model.hunt && !$.model.place ? $.model.sheet : "peek" })
        return $.run(planRoute($.model.me, { x, y }))
      },
      ReceivedRoute: ($, { route }) => $.evolve({ route, sheet: $.model.hunt && !$.model.place ? $.model.sheet : "peek" }),
      ClearedRoute: ($) => $.evolve({ route: null, huntTarget: null }),
      ToggledFound: ($, { id, category }) => {
        const was = isFound($.model.found, id)
        const found = was ? $.model.found.filter((f) => !f.endsWith(`|${id}`)) : [...$.model.found, foundEntry(category, id)]
        const next = $.evolve({ found }).run(Remember.make({ found, me: $.model.me }).pipe(Command.asNoop), ...(was ? [] : [Haptic.make({ kind: "success" }).pipe(Command.asNoop)]))
        // Found the one being routed to: the route ends there.
        return !was && $.model.huntTarget === id ? next.evolve({ huntTarget: null, route: null }) : next
      },
      StartedHunt: ($, { category }) =>
        $.evolve({ ...cleared, intent: null, hunt: category, huntHits: [], huntTarget: null, route: null, query: "", sheet: "half" })
          .run(SyncUrl.make({ place: null }).pipe(Command.asNoop))
          .run(category === FLAMINGOS.category ? loadIntent("flamingos", $.model) : loadHunt(category, $.model.me ?? CENTRE, false)),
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
        $.evolve({ ...cleared, intent: null, query: "", sheet: "half" })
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

    // What the map highlights: the open place, an entity's places, a ranking's leaders, results, or the hunt.
    // A search with goal suggestions lights only those (what was meant), not every place whose name matched.
    const entityPlaces = model.entity ? placesOf(model.entity).slice(0, 60) : []
    const suggested = model.suggest?.options.flatMap((o) => o.places.slice(0, 3)) ?? []
    const resultHits = suggested.length > 0 ? suggested : model.search?.hits.slice(0, 20) ?? []
    const huntOpen = model.huntHits.filter((hit) => !isFound(model.found, hit.place.id))
    const leaders = model.intent && model.intent !== "plan"
      ? model.previews.flatMap((d) => placesOf(d).slice(0, 12).map((p, i) => ({ ...p, name: d.entity.name, color: intentColor(model.intent!), label: i === 0 })))
      : []
    const markers: ReadonlyArray<{ id: string; name: string; x: number; y: number; color: string; label?: boolean }> = model.place
      ? [{ id: model.place.hit.place.id, name: model.place.hit.place.name, ...model.place.hit.place.position, color: colorOf(model.place.hit) }]
      : model.entity
      ? entityPlaces.map((p, i) => ({ ...p, name: model.entity!.entity.name, color: intentColor(model.intent ?? ""), label: i === 0 }))
      : model.intent
      ? leaders
      : resultHits.length > 0
      ? resultHits.map((m) => ({ id: m.place.id, name: m.place.name, ...m.place.position, color: colorOf(m) }))
      : huntOpen.map((m) => ({ id: m.place.id, name: m.place.name, ...m.place.position, color: colorOf(m) }))
    const uniqueMarkers = markers
      .filter((m, i) => markers.findIndex((n) => n.id === m.id) === i)
      .map((m) => ({ id: m.id, name: m.name, x: m.x, y: m.y, color: m.color, label: m.label ?? true }))

    const origin = globalThis.location?.origin ?? ""

    const ShareButton = (label: string, title: string, url: string) =>
      h.button
        .class("icon-btn")
        .attr("type", "button")
        .attr("aria-label", label)
        .on("click", AppMessage.PressedShare({ title, url }))
        .children(h.i.class("ico").attr("aria-hidden", "true").attr("style", iconMask("share")))

    /** The open card's actions, in the bottom third where a thumb rests: Route first. */
    const Dock = () => {
      const place = model.place
      const entity = model.entity
      if (!place && !entity) return false
      const routeButton = (to: Xy, name: string) => {
        const ready = model.routePreview && model.routePreview.x === to.x && model.routePreview.y === to.y ? model.routePreview.route : null
        return h.button
          .class("btn primary dock-main")
          .attr("type", "button")
          .attr("aria-label", ready ? `Route to ${name}: ${fmtDistance(ready.distance)}, about ${fmtTime(ready.seconds)}` : `Route to ${name}`)
          .on("click", AppMessage.RequestedRoute({ x: to.x, y: to.y }))
          .children(h.span.children("Route"), ready && h.span.class("dock-eta").children(fmtTime(ready.seconds)))
      }
      if (place) {
        const p = place.hit.place
        const found = isFound(model.found, p.id)
        return h.div.class("dock").attr("data-snap", model.sheet).attr("role", "toolbar").attr("aria-label", `${p.name} actions`).children(
          routeButton(p.position, p.name),
          place.category.collectible &&
            h.button
              .class(`btn ${found ? "found" : ""}`)
              .attr("type", "button")
              .attr("aria-pressed", found ? "true" : "false")
              .on("click", AppMessage.ToggledFound({ id: p.id, category: p.category }))
              .children(found ? "Found" : "Mark found"),
          ShareButton(`Share ${p.name}`, p.name, `${origin}/?place=${encodeURIComponent(p.id)}`)
        )
      }
      const e = entity!.entity
      const places = placesOf(entity!)
      const set = e.type === "collectible" ? e.id.replace(/^collectible:/, "") : null
      return h.div.class("dock").attr("data-snap", model.sheet).attr("role", "toolbar").attr("aria-label", `${e.name} actions`).children(
        places.length === 1 && routeButton(places[0]!, e.name),
        places.length > 1 &&
          h.button.class("btn primary dock-main").attr("type", "button").on("click", AppMessage.SnappedSheet({ snap: "peek" })).children(
            e.type === "vehicle" ? `See ${places.length} spawns` : `See ${places.length} on the map`
          ),
        set !== null && categoryById.has(set) &&
          h.button.class("btn").attr("type", "button").on("click", AppMessage.StartedHunt({ category: set })).children("Hunt"),
        ShareButton(`Share ${e.name}`, e.name, e.url)
      )
    }

    const StatusDot = (status: Verification) =>
      h.span.class("status-dot").attr("style", `--s:${STATUS_COLOR[status]}`).attr("title", STATUS_NAME[status]).attr("aria-label", STATUS_NAME[status])

    const HitRow = (hit: PlaceHit, extra?: { readonly check?: boolean; readonly more?: number }) =>
      h.li.key(hit.place.id).class("flex items-center").children(
        h.button
          .class("row group min-w-0 flex-1")
          .on("click", AppMessage.OpenedPlace({ id: hit.place.id }))
          .children(
            blip(hit.place.category, hit.layer, colorOf(hit)),
            h.span.class("min-w-0 flex-1").children(
              h.span.class("block truncate text-[15px] text-slate-100 group-hover:text-white").children(hit.place.name),
              h.span.class("block truncate text-xs text-slate-400").children(
                [hit.categoryName, extra?.more ? `${extra.more + 1} places` : hit.place.area[0]].filter(Boolean).join(", ")
              )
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

    /** Places that share a name and category (one car's spawn points, say) read as one row. */
    const GroupedHits = (hits: ReadonlyArray<PlaceHit>, limit: number) => {
      const groups = new Map<string, { hit: PlaceHit; more: number }>()
      for (const hit of hits) {
        const key = `${hit.place.category}|${hit.place.name.toLowerCase()}`
        const group = groups.get(key)
        if (group) group.more++
        else groups.set(key, { hit, more: 0 })
      }
      return [...groups.values()].slice(0, limit).map(({ hit, more }) => HitRow(hit, { more }))
    }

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
        aside && h.span.class("truncate text-xs text-slate-400").children(aside)
      )

    const ThingRow = (thing: { readonly id: string; readonly name: string; readonly type: string }, chapter?: number | null) =>
      h.li.key(thing.id).children(
        h.button.class("row group w-full").on("click", AppMessage.OpenedEntity({ id: thing.id })).children(
          h.span.class("type-tag").children(TYPE_NAME[thing.type] ?? thing.type),
          h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100 group-hover:text-white").children(thing.name),
          chapter != null && h.span.class("chapter").children(`Ch ${chapter}`)
        )
      )

    /** One instant result: a place name (and how many places share it). */
    const LocalPlaceRow = (p: Found["places"][number]) =>
      h.li.key(`${p.category}|${p.id}`).children(
        h.button.class("row group w-full").on("click", AppMessage.OpenedPlace({ id: p.id })).children(
          blip(p.category, p.layer, p.color),
          h.span.class("min-w-0 flex-1").children(
            h.span.class("block truncate text-[15px] text-slate-100 group-hover:text-white").children(p.name),
            h.span.class("block truncate text-xs text-slate-400").children([p.categoryName, p.count > 1 ? `${p.count} places` : p.area].filter(Boolean).join(", "))
          ),
          model.me && h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(fmtDistance(distance(p, model.me)))
        )
      )

    /** Results as you type, from the index in the page: the intent it names, records, places, kinds of place. */
    const LocalResults = (found: Found) => {
      const q = model.query.trim()
      const me = model.me
      const places = NEAR_ME.test(model.query) && me ? [...found.places].sort((a, b) => distance(a, me) - distance(b, me)) : found.places
      const none = !found.intent && found.places.length + found.things.length + found.categories.length === 0
      const intent = found.intent ? INTENTS.find((i) => i.id === found.intent) : undefined
      return h.div.class("flex flex-col gap-5").children(
        intent &&
          h.button.class("intent-row mx-3").attr("style", `--accent:${intent.color}`).on("click", AppMessage.PickedIntent({ intent: intent.id })).children(
            h.span.class("intent-icon").attr("aria-hidden", "true").children(h.i.class("ico").attr("style", iconMask(intent.id))),
            h.span.class("min-w-0 flex-1").children(h.span.class("rank-name").children(intent.title), h.span.class("rank-meta").children(intent.sub))
          ),
        found.things.length > 0 &&
          h.section.children(GroupTitle("In the game", "#c4b5fd"), h.ul.class("px-1").children(found.things.map((t) => ThingRow(t, t.chapter)))),
        places.length > 0 &&
          h.section.children(GroupTitle(NEAR_ME.test(model.query) && me ? "Closest" : "Places", "#7dd3fc"), h.ul.class("px-1").children(places.map(LocalPlaceRow))),
        found.categories.length > 0 &&
          h.section.children(
            GroupTitle("Kinds of place", "#94a3b8"),
            h.ul.class("px-1").children(found.categories.map((c) =>
              h.li.key(c.id).children(
                h.button.class("row group w-full").on("click", AppMessage.PickedChip({ query: c.name })).children(
                  blip(c.id, c.layer, c.color),
                  h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100").children(c.name),
                  h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(`${c.count.toLocaleString("en-US")}`)
                )
              )
            ))
          ),
        none && h.p.class("px-4 pt-2 text-sm text-slate-300").children(`No names match “${q}”.`),
        h.button.class("deep-row mx-3").attr("type", "button").on("click", AppMessage.SubmittedQuery()).children(
          h.span.class("min-w-0 flex-1 truncate").children(`Search everything for “${q}”`),
          h.span.class("deep-key").attr("aria-hidden", "true").children("Enter")
        )
      )
    }

    const Results = () => {
      // Typing: the local index answers every keystroke until the API's answer for these words arrives.
      const apiAnswered = model.search !== null || model.suggest !== null || model.things !== null
      if (!apiAnswered && model.local && model.local.query === model.query && model.query.trim() !== "") return h.div.class("flex flex-col gap-5").children(LocalResults(model.local))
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
                h.ul.class("px-1").children(GroupedHits(option.places, 3))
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
            h.ul.class("px-1").children(GroupedHits(model.search.hits, 30))
          ),
        nothing && h.p.class("px-4 py-6 text-center text-sm text-slate-400").children(`Nothing for “${model.query}”. Try one of the chips under the search.`)
      )
    }

    const Facts = (details: ReadonlyArray<EntityDetail>, skip?: ReadonlySet<string>) => {
      const facts = details.flatMap((d) => mergedFacts(d.entity).filter((f) => !skip?.has(f.key)).map((f) => ({ ...f, key: `${d.entity.id}:${f.key}` })))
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
      // An unknown chapter says nothing a player can use, so it is left out.
      const c = details.map((d) => chapterOf(d.entity)).find((c) => c.chapter !== null)
      if (!c) return false
      return h.span.class("chapter").attr("title", STATUS_NAME[c.status]).children(
        `Chapter ${c.chapter}`,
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
      const attrs = Object.entries(p.attributes).filter(([k]) => !["speciesId"].includes(k))
      const entities = model.placeEntities
      return h.article.class("card rise flex flex-col gap-4 pb-2").attr("style", `--accent:${color}`).onMount(AttachSwipe({}).pipe(Mount.map(() => AppMessage.SwipedCard()))).children(
        h.header.class("card-head").children(
          blip(p.category, detail.hit.layer, color, "big"),
          h.div.class("min-w-0 flex-1").children(
            h.p.class("text-[13px] font-semibold").attr("style", `color:${color}`).children(detail.category.name),
            h.h2.class("text-[22px] font-semibold leading-tight tracking-[-0.01em] text-white").children(p.name),
            h.p.class("mt-0.5 truncate text-[13px] text-slate-400").children(
              [p.area[0], model.me ? `${fmtDistance(distance(p.position, model.me))} away` : null].filter(Boolean).join(", ")
            )
          ),
          h.button.class("close").attr("aria-label", `Close ${p.name}`).on("click", AppMessage.ClosedPlace())
        ),
        ((detail.category.collectible && model.hunt !== p.category) || entities.some((e) => chapterOf(e.entity).chapter !== null)) && h.div.class("flex flex-wrap items-center gap-2 px-4").children(
          detail.category.collectible && model.hunt !== p.category &&
            h.button
              .class("btn ghost")
              .attr("aria-label", `Hunt ${detail.category.name}: ${foundIn(model.found, p.category)} of ${totalOf(detail.category)} found`)
              .on("click", AppMessage.StartedHunt({ category: p.category })).children(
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
        h.p.class("px-4 text-[11px] text-slate-400").children(
          `${p.position.x.toFixed(0)}, ${p.position.y.toFixed(0)}${p.position.z !== undefined ? `, ${p.position.z.toFixed(0)}` : ""} · ${detail.sources.map((s) => s.name).join(", ")} · `,
          h.a.class("underline decoration-slate-600 hover:text-slate-300").attr("href", detail.hit.url).children("Page")
        )
      )
    }

    /** A vehicle's 0–10 ratings as bars. */
    const Ratings = (detail: EntityDetail) => {
      const ratings = ratingsOf(detail.entity)
      if (ratings.length === 0) return false
      return h.dl.class("ratings mx-4").children(
        ratings.map((r) =>
          h.div.key(r.key).class("rating").children(
            h.dt.children(r.label, StatusDot(r.status)),
            h.dd.children(h.span.class("bar").attr("style", `--v:${Math.min(1, r.value / 10)}`), h.b.children(r.value.toFixed(1)))
          )
        )
      )
    }

    const EntityCard = (detail: EntityDetail) => {
      const e = detail.entity
      const places = placesOf(detail)
      const isVehicle = e.type === "vehicle"
      const accent = model.intent ? intentColor(model.intent) : "#c4b5fd"
      const kind = isVehicle ? vehicleRow(e).kind : e.type === "robbery" ? scoreRow(e).kind : null
      return h.article.class("card rise flex flex-col gap-4 pb-2").attr("style", `--accent:${accent}`).onMount(AttachSwipe({}).pipe(Mount.map(() => AppMessage.SwipedCard()))).children(
        h.header.class("card-head").children(
          h.div.class("min-w-0 flex-1").children(
            h.p.class("card-kind").children(kind ?? TYPE_NAME[e.type] ?? e.type),
            h.h2.class("text-[24px] font-semibold leading-tight tracking-[-0.015em] text-white").children(e.name),
            e.area && e.area.length > 0 && h.p.class("mt-0.5 truncate text-[13px] text-slate-400").children(e.area[0])
          ),
          h.button.class("close").attr("aria-label", `Close ${e.name}`).on("click", AppMessage.ClosedEntity())
        ),
        chapterOf(e).chapter !== null && h.div.class("flex flex-wrap items-center gap-2 px-4").children(Chapter([detail])),
        Ratings(detail),
        e.summary && h.p.class("px-4 text-[15px] leading-relaxed text-slate-200").children(e.summary),
        Facts([detail], isVehicle ? RATING_KEYS : undefined),
        Linked([detail], []),
        places.length > 0 &&
          h.section.children(
            GroupTitle(isVehicle ? "Spawns" : "On the map", accent, places.length > 8 ? `${places.length}` : undefined),
            h.ul.class("px-1").children(
              places.slice(0, 8).map((p) =>
                h.li.key(p.id).children(
                  h.button.class("row group w-full").on("click", AppMessage.OpenedPlace({ id: p.id })).children(
                    h.span.class("pin-dot"),
                    h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100").children(p.name === e.name && p.area ? p.area : p.name),
                    model.me && h.span.class("shrink-0 text-xs tabular-nums text-slate-400").children(fmtDistance(distance(p, model.me)))
                  )
                )
              )
            )
          ),
        h.p.class("px-4 text-[11px] text-slate-400").children(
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
                  h.span.class("tabular-nums text-slate-400").children(count.toLocaleString())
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

    const IntentHead = (intent: IntentId, aside?: string | false) =>
      h.header.class("intent-head").attr("style", `--accent:${intentColor(intent)}`).children(
        h.span.class("intent-icon").attr("aria-hidden", "true").children(h.i.class("ico").attr("style", iconMask(intent))),
        h.div.class("min-w-0 flex-1").children(
          h.h2.class("text-[22px] font-semibold leading-tight tracking-[-0.015em] text-white").children(INTENT_TITLE[intent]),
          aside && h.p.class("mt-0.5 text-[13px] text-slate-400").children(aside)
        ),
        ShareButton(`Share ${INTENT_TITLE[intent]}`, INTENT_TITLE[intent], `${origin}/?intent=${intent}${intent === "plan" ? `&chapter=${model.chapter}` : ""}`)
      )

    /** The coverage line under a ranking: how many records know what it is ranked by. */
    const Coverage = (page: EntityPage, noun: string, what: string) => {
      const c = page.coverage[0]
      return c && c.unknown > 0 && h.p.class("px-4 text-[12px] leading-relaxed text-slate-400").children(
        `Ranked by ${what}. ${c.known} of ${c.known + c.unknown} ${noun} have one on record; the rest are unknown, not zero.`
      )
    }

    const CarsList = (page: EntityPage) => {
      const rows = uniqueByName(page.items.map(vehicleRow))
      return h.ol.class("rank-list").children(
        rows.map((v, i) =>
          h.li.key(v.id).children(
            h.button.class("rank-row").on("click", AppMessage.OpenedEntity({ id: v.id })).children(
              h.span.class("rank-n").children(String(i + 1)),
              h.span.class("min-w-0 flex-1").children(
                h.span.class("rank-name").children(v.name),
                h.span.class("rank-meta").children(
                  [v.kind, v.spawns !== null ? `${v.spawns} ${v.spawns === 1 ? "spawn" : "spawns"}` : null].filter(Boolean).join(", "),
                  v.chapter !== null && h.span.class("ch").children(`Ch ${v.chapter}`)
                )
              ),
              v.speed !== null &&
                h.span.class("rank-stat").attr("aria-label", `Speed rating ${v.speed.toFixed(1)} of 10`).children(
                  h.b.children(v.speed.toFixed(1)),
                  h.span.class("bar").attr("style", `--v:${Math.min(1, v.speed / 10)}`)
                )
            )
          )
        )
      )
    }

    const ScoresList = (page: EntityPage) => {
      const rows = page.items.map(scoreRow)
      return h.ol.class("rank-list").children(
        rows.map((r) =>
          h.li.key(r.id).children(
            h.button.class("rank-row").on("click", AppMessage.OpenedEntity({ id: r.id })).children(
              h.span.class("min-w-0 flex-1").children(
                h.span.class("rank-name").children(r.name),
                h.span.class("rank-meta").children(
                  r.security && h.span.class(`sec ${r.security}`).children(`${r.security[0]!.toUpperCase()}${r.security.slice(1)} security`),
                  r.kind && h.span.children(r.kind),
                  r.chapter !== null && h.span.class("ch").children(`Ch ${r.chapter}`)
                )
              ),
              r.take && h.span.class("rank-take").children(r.take)
            )
          )
        )
      )
    }

    const RankingSkeleton = () =>
      h.ul.class("flex flex-col gap-1 px-4").attr("aria-busy", "true").children(
        [0, 1, 2, 3, 4, 5].map((i) =>
          h.li.key(String(i)).class("flex items-center gap-4 py-3").children(
            h.span.class("h-4 w-4 rounded bg-white/[0.07] animate-pulse"),
            h.span.class("flex-1").children(
              h.span.class("block h-3.5 w-1/2 rounded bg-white/[0.09] animate-pulse"),
              h.span.class("mt-2 block h-2.5 w-1/3 rounded bg-white/[0.05] animate-pulse")
            ),
            h.span.class("h-5 w-10 rounded bg-white/[0.07] animate-pulse")
          )
        )
      )

    const Ranking = (intent: "cars" | "scores") =>
      h.div.class("rise flex flex-col gap-3").children(
        IntentHead(intent, intent === "cars" ? "Speed rating out of 10, and where they spawn" : "Highest reported take first"),
        model.intentPage
          ? intent === "cars" ? CarsList(model.intentPage) : ScoresList(model.intentPage)
          : RankingSkeleton(),
        model.intentPage && Coverage(model.intentPage, intent === "cars" ? "vehicles" : "targets", intent === "cars" ? "speed rating" : "reported take")
      )

    const Planner = () =>
      h.div.class("rise flex flex-col gap-4").children(
        IntentHead("plan", "What a chapter opens up, ranked"),
        h.div.class("seg mx-4").attr("role", "radiogroup").attr("aria-label", "Your chapter").children(
          h.span.class("seg-label").children("Chapter"),
          [1, 2, 3, 4, 5].map((n) =>
            h.button
              .key(String(n))
              .class(n === model.chapter ? "on" : "")
              .attr("type", "button")
              .attr("role", "radio")
              .attr("aria-checked", n === model.chapter ? "true" : "false")
              .on("click", AppMessage.PickedChapter({ chapter: n }))
              .children(String(n))
          )
        ),
        model.plan
          ? h.div.class("flex flex-col gap-5").children(
            model.plan.sections.filter((section) => section.candidates.length > 0).map((section) =>
              h.section.key(section.kind).children(
                GroupTitle(PLAN_SECTION[section.kind] ?? section.kind, "#5ad7ff", section.total > section.candidates.length ? `${section.total}` : undefined),
                h.ul.class("px-1").children(
                  section.candidates.map((c) =>
                    h.li.key(c.id).children(
                      h.button.class("row group w-full").on("click", AppMessage.OpenedEntity({ id: c.id })).children(
                        h.span.class("min-w-0 flex-1 truncate text-[15px] text-slate-100 group-hover:text-white").children(c.name),
                        candidateValue(section.kind, c) && h.span.class("shrink-0 text-[14px] font-semibold tabular-nums text-white").children(candidateValue(section.kind, c)!)
                      )
                    )
                  )
                )
              )
            )
          )
          : RankingSkeleton()
      )

    const showingResults = model.searching || model.search !== null || model.suggest !== null || (model.local !== null && model.query.trim() !== "")
    const hint = CHIPS[model.hint % CHIPS.length]!

    const Chips = () =>
      h.div.class("chip-row").children(
        INTENTS.map((intent) =>
          h.button
            .key(intent.id)
            .class(`chip intent ${model.intent === intent.id || (intent.id === "flamingos" && model.hunt === FLAMINGOS.category) ? "on" : ""}`)
            .attr("type", "button")
            .attr("style", `--c:${intent.color}`)
            .on("click", AppMessage.PickedIntent({ intent: intent.id }))
            .children(h.span.children(h.i.class("ico").attr("aria-hidden", "true").attr("style", iconMask(intent.id)), INTENT_TITLE[intent.id]))
        ),
        model.query === "" && model.recent.map((query) =>
          h.button
            .key(`recent:${query}`)
            .class("chip recent")
            .attr("type", "button")
            .attr("aria-label", `Search again: ${query}`)
            .on("click", AppMessage.PickedChip({ query }))
            .children(h.span.children(h.i.class("ico").attr("aria-hidden", "true").attr("style", iconMask("recent")), query))
        ),
        (model.me ? [{ label: "near me", query: "near me" }, ...CHIPS] : CHIPS).filter((chip) => !(model.query === "" && model.recent.includes(chip.query))).map((chip) =>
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
      : model.intent === "plan"
      ? Planner()
      : model.intent
      ? Ranking(model.intent)
      : showingResults
      ? Results()
      : huntCategory
      ? HuntPanel(huntCategory)
      : h.div.class("flex flex-col gap-5").children(HuntShelf(), LayerList())

    // Read out by screen readers as results arrive.
    const localCount = model.local && model.local.query === model.query ? model.local.places.length + model.local.things.length + model.local.categories.length : 0
    const statusLine = model.place ? `${model.place.hit.place.name} open`
      : model.entity ? `${model.entity.entity.name} open`
      : model.search ? `${model.search.total} places found`
      : localCount > 0 ? `${localCount} matches`
      : model.intentPage && model.intent ? `${INTENT_TITLE[model.intent]}: ${model.intentPage.items.length} ranked`
      : ""

    const flamingoSet = categoryById.get(FLAMINGOS.category)
    const flamingosFound = foundIn(model.found, FLAMINGOS.category)
    const flamingoTotal = flamingoSet ? totalOf(flamingoSet) : FLAMINGOS.total

    return h.div.class("relative h-dvh w-full overflow-hidden text-slate-200").onMount(
      AttachLanding({
        open: model.landing,
        subs: {
          flamingos: flamingosFound > 0 ? `${flamingosFound} of ${flamingoTotal} found` : `${flamingoTotal} to find`,
          // Until a chapter is picked, keep the landing's own "Plan by chapter".
          plan: readStored<number | null>(CHAPTER_KEY, null) === null ? "Plan by chapter" : `Chapter ${model.chapter}, planned`
        }
      }).pipe(Mount.map(fromLanding))
    ).children(
      h.div.class("absolute inset-0").children(model.mapOn && h.div.class("h-full w-full").onMount(
        AttachMap({
          layers: layers.map((l) => ({ id: l.id, visible: isVisible(l) })),
          dim: uniqueMarkers.length > 0 || model.route !== null || model.intent === "plan",
          markers: uniqueMarkers,
          focus: model.place ? { x: model.place.hit.place.position.x, y: model.place.hit.place.position.y } : null,
          selected: model.place ? model.place.hit.place.id : null,
          me: model.me,
          route: model.route?.path ?? [],
          found: foundIds(model.found)
        }).pipe(Mount.map(fromMap))
      ), h.div.class("map-vignette")),
      // Home: back to the landing. Phones only; the side panel's wordmark does it on desktop.
      h.button
        .class("hud-btn brand-btn absolute left-[calc(12px+env(safe-area-inset-left))] top-[max(12px,env(safe-area-inset-top))] z-[5] sm:hidden")
        .attr("aria-label", "Leonida Atlas home")
        .on("click", AppMessage.OpenedLanding())
        .children(h.span.class("mark")),
      huntCategory &&
        h.button
          // Between the home button and the right-hand buttons, never over them.
          .class("hud-pill absolute left-[calc(64px+env(safe-area-inset-left))] top-[max(12px,env(safe-area-inset-top))] z-[5] max-w-[calc(100vw-180px)] sm:left-[424px] sm:max-w-none")
          .attr("style", `--accent:${layerById.get(huntCategory.layer)?.color ?? "#f5b942"}`)
          .on("click", AppMessage.ShowedHunt())
          .children(
            ring(foundIn(model.found, huntCategory.id), totalOf(huntCategory), layerById.get(huntCategory.layer)?.color ?? "#f5b942", 26),
            h.span.class("min-w-0 truncate").children(huntCategory.name),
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
                h.button.class("wordmark").attr("aria-label", "Leonida Atlas home").on("click", AppMessage.OpenedLanding()).children(h.span.class("mark"), "Leonida Atlas"),
                h.nav.class("flex gap-3 text-xs text-slate-400").children(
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
                    ? h.kbd.class("pointer-events-none absolute right-3 top-1/2 hidden -translate-y-1/2 rounded border border-white/15 px-1.5 text-[11px] text-slate-400 sm:block").children("/")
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
              !model.place && !model.entity && Chips(),
              model.error && h.p.class("mt-2 px-1 text-xs text-rose-300").attr("role", "alert").children(model.error)
            )
          ),
          h.div.class(`sheet-body ${model.place || model.entity ? "has-dock" : ""}`).attr("data-sheet-scroll", "")
            .onMount(AttachEdgeSwipe({ enabled: canGoBack(model) }).pipe(Mount.map(() => AppMessage.SwipedBack())))
            .children(
            h.p.class("sr-only").attr("role", "status").attr("aria-live", "polite").children(statusLine),
            model.route && !(model.hunt && model.huntTarget && !model.place) && RoutePanel(model.route),
            body,
            h.footer.class("mt-auto px-4 pt-6 text-[11px] leading-relaxed text-slate-400").children(
              h.p.class("hidden sm:block").children(
                h.kbd.class("rounded border border-white/10 px-1").children("/"), " search  ",
                h.kbd.class("rounded border border-white/10 px-1").children("esc"), " back"
              ),
              h.p.children("Data: GTAVIMap · gtadb.org (CC BY 4.0) · DurtyFree · gta6help. Fan project, not affiliated with Rockstar Games.")
            )
          )
        ),
      Dock(),
      model.toast && h.div.class("toast rise").attr("role", "status").children(model.toast)
    )
  },
  subscriptions: ($) => [
    HtmlSubscription.keySequences([
      { key: "/", message: AppMessage.PressedFocusSearch() },
      { key: "Escape", message: AppMessage.PressedEscape(), whileTyping: true }
    ]),
    // The search box cycles through examples while it's empty (and on screen).
    $.model.query === "" && !$.model.landing && Subscription.make("hint", Stream.tick("2600 millis").pipe(Stream.drop(1), Stream.map(() => AppMessage.RotatedHint()))),
    // Back and forward move between the landing and the map.
    Subscription.make("history", Stream.fromEventListener<PopStateEvent>(globalThis, "popstate").pipe(
      Stream.map(() => AppMessage.PoppedHistory({ map: onMap() }))
    ))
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

/** Keeps `?place=` in the address bar in step with the open place; a consumed `?q=` or `?intent=` goes. */
class SyncUrl extends Command.Service<SyncUrl>()("atlas/SyncUrl", { args: { place: Schema.NullOr(Schema.String) } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ place }) =>
    Effect.sync(() => {
      const url = new URL(location.href)
      if (place) url.searchParams.set("place", place)
      else url.searchParams.delete("place")
      for (const key of [...DEEP_PARAMS, "chapter"]) if (key !== "place") url.searchParams.delete(key)
      if (url.href !== location.href) history.replaceState(history.state, "", url)
    })))
}

const MAP_STATE = "leonida-atlas:map"
const onMap = () => (history.state as { readonly atlas?: string } | null)?.atlas === MAP_STATE

/**
 * Leaving the landing is a step in the browser's history, so Back (or the
 * edge swipe) returns to it; opening the landing again steps back.
 */
class SyncHistory extends Command.Service<SyncHistory>()("atlas/SyncHistory", { args: { map: Schema.Boolean } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ map }) =>
    Effect.sync(() => {
      if (map && !onMap()) history.pushState({ atlas: MAP_STATE }, "", location.href)
      else if (!map && onMap()) history.back()
    })))
}

/** Remembers the player's chapter for the planner. */
class StoreChapter extends Command.Service<StoreChapter>()("atlas/StoreChapter", { args: { chapter: Schema.Finite } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ chapter }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(CHAPTER_KEY, JSON.stringify(chapter))
      } catch {
        // Storage can be full or disabled; the planner still works for this visit.
      }
    })))
}

/** Remembers recent searches. */
class StoreRecent extends Command.Service<StoreRecent>()("atlas/StoreRecent", { args: { recent: Schema.Array(Schema.String) } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ recent }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(RECENT_KEY, JSON.stringify(recent))
      } catch {
        // Storage can be full or disabled; recent searches last for this visit.
      }
    })))
}

/** The instant search: the local index (Find.ts) against what is typed, on every keystroke. */
class LocalFind extends Command.Service<LocalFind>()("atlas/LocalFind", { args: { query: Schema.String }, success: AppMessage, mode: "switch" }) {
  static readonly layer = this.toLayer(Effect.succeed(({ query }) =>
    Effect.tryPromise(() => findIndex()).pipe(
      Effect.map((index) => AppMessage.ReceivedLocal({ result: findLocal(index, query) })),
      Effect.orElseSucceed(() => AppMessage.Ignored())
    )))
}

/**
 * An intent's answer from its precomputed bundle (IntentData.ts), which the
 * landing prefetched: a ranking with its leaders, a chapter's plan, or the
 * flamingo hunt. Anything missing or malformed reports a miss, and the app
 * asks the API instead.
 */
class LoadIntent extends Command.Service<LoadIntent>()("atlas/LoadIntent", {
  args: { intent: Schema.String, chapter: Schema.Finite, from: Schema.NullOr(Schema.Struct({ x: Schema.Finite, y: Schema.Finite })) },
  success: AppMessage
}) {
  static readonly layer = this.toLayer(Effect.succeed(({ intent, chapter, from }) => {
    const missed = AppMessage.MissedIntentBundle({ intent, chapter })
    return Effect.gen(function*() {
      const url = intentUrl(intent as IntentId)
      if (!url) return missed
      const raw = yield* Effect.tryPromise(() => fetchJson(url))
      if (intent === "cars" || intent === "scores") {
        const bundle = yield* Schema.decodeUnknownEffect(RankingBundle)(raw)
        return AppMessage.ReceivedIntentBundle({ intent, page: bundle.page, previews: bundle.previews })
      }
      if (intent === "plan") {
        const bundle = yield* Schema.decodeUnknownEffect(PlanBundle)(raw)
        const plan = bundle.chapters.find((c) => c.chapter === chapter)?.plan
        return plan ? AppMessage.ReceivedPlan({ chapter, plan }) : missed
      }
      if (intent === "flamingos") {
        const bundle = yield* Schema.decodeUnknownEffect(HuntBundle)(raw)
        return AppMessage.ReceivedHunt({ category: bundle.category, hits: from ? measuredFrom(bundle.hits, from) : bundle.hits, go: false })
      }
      return missed
    }).pipe(Effect.orElseSucceed(() => missed))
  }))
}

/** The native share sheet where there is one; otherwise the link goes to the clipboard. */
class Share extends Command.Service<Share>()("atlas/Share", { args: { title: Schema.String, url: Schema.String }, success: AppMessage }) {
  static readonly layer = this.toLayer(Effect.succeed(({ title, url }) =>
    Effect.promise(async () => {
      if (typeof navigator.share === "function") {
        try {
          await navigator.share({ title: `${title}, Leonida Atlas`, url })
          buzz(HAPTIC.success)
          return AppMessage.Shared({ how: "shared" })
        } catch (error) {
          if ((error as { readonly name?: string } | null)?.name === "AbortError") return AppMessage.Shared({ how: "cancelled" })
        }
      }
      try {
        await navigator.clipboard.writeText(url)
        buzz(HAPTIC.success)
        return AppMessage.Shared({ how: "copied" })
      } catch {
        return AppMessage.Shared({ how: "failed" })
      }
    })))
}

/** Clears a confirmation after a moment; a newer one restarts the wait. */
class DismissToast extends Command.Service<DismissToast>()("atlas/DismissToast", { args: {}, success: AppMessage, mode: "switch" }) {
  static readonly layer = this.toLayer(Effect.succeed(() => Effect.sleep(Duration.millis(2400)).pipe(Effect.as(AppMessage.DismissedToast()))))
}

/** A short vibration where the device has one (haptics.ts). */
class Haptic extends Command.Service<Haptic>()("atlas/Haptic", { args: { kind: Schema.Literals(["tick", "press", "success"]) } }) {
  static readonly layer = this.toLayer(Effect.succeed(({ kind }) => Effect.sync(() => buzz(HAPTIC[kind]))))
}

export const AppLayers = Layer.mergeAll(
  Remember.layer,
  FocusSearch.layer,
  SyncUrl.layer,
  SyncHistory.layer,
  StoreChapter.layer,
  StoreRecent.layer,
  LocalFind.layer,
  LoadIntent.layer,
  Share.layer,
  DismissToast.layer,
  Haptic.layer
)
