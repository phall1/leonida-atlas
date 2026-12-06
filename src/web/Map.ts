import * as maplibregl from "maplibre-gl"
import type { ExpressionSpecification, GeoJSONSource, LayerSpecification, MapGeoJSONFeature, StyleSpecification } from "maplibre-gl"
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url"
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { fromLngLat, toLngLat } from "../domain/World.ts"
import { blipImage, GLYPHS } from "./icons.ts"
import { DESKTOP_MIN_WIDTH, FIT_PADDING, SHELL_BOUNDS, SHELL_COLORS as C, TILE_BOUNDS } from "./shell.ts"
import tiles from "./tiles.json"

/** What the map reports back to the app. */
export type MapEvent =
  | { readonly _tag: "ClickedPlace"; readonly id: string; readonly x: number; readonly y: number }
  | { readonly _tag: "ClickedMap"; readonly x: number; readonly y: number }

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
const MapLayer = Schema.Struct({ id: Schema.String, visible: Schema.Boolean })
const Marker = Schema.Struct({ id: Schema.String, name: Schema.String, x: Schema.Finite, y: Schema.Finite, color: Schema.String })

/**
 * The worker script is preloaded by the page (see vite.config.ts); taking it
 * from that preload as a blob means it downloads once, starting with the HTML.
 * If that fails, MapLibre loads it by URL.
 */
const workerReady = fetch(workerUrl, { mode: "cors", credentials: "same-origin" })
  .then((response) => (response.ok ? response.blob() : Promise.reject(new Error(String(response.status)))))
  .then((blob) => maplibregl.setWorkerUrl(URL.createObjectURL(new Blob([blob], { type: "text/javascript" }))))
  .catch(() => maplibregl.setWorkerUrl(workerUrl))

const origin = globalThis.location?.origin ?? ""
const FONT = ["Open Sans Semibold"]
const colors: Record<string, string> = tiles.colors

/** Layer colour by the feature's `l` (layer id). */
const layerColor: ExpressionSpecification = ["match", ["get", "l"], ...Object.entries(colors).flat(), "#cbd5e1"] as unknown as ExpressionSpecification

/**
 * Dots fade in as their tier arrives (tier 1 at zoom 12, 2 at 13, 3 at 15;
 * the tiles hold each tier only from that zoom). `fade` dims everything for
 * search results; found collectibles stay faint.
 */
const dotOpacity = (fade: number, found: ReadonlyArray<string>): ExpressionSpecification => {
  const isFound: ExpressionSpecification = ["in", ["get", "id"], ["literal", [...found]]]
  const at = (value: ExpressionSpecification | number): ExpressionSpecification => ["case", isFound, 0.22 * fade, ["*", value, fade]]
  return [
    "interpolate", ["linear"], ["zoom"],
    12, at(0.45),
    12.6, at(["case", [">", ["get", "t"], 1], 0.45, 1]),
    13, at(["case", [">", ["get", "t"], 1], 0.45, 1]),
    13.6, at(["case", [">", ["get", "t"], 2], 0.45, 1]),
    15, at(["case", [">", ["get", "t"], 2], 0.45, 1]),
    15.6, at(1)
  ]
}

const inLayers = (visible: ReadonlyArray<string>): ExpressionSpecification => ["in", ["get", "l"], ["literal", [...visible]]]

const PLACE_LAYERS = ["markers", "places-icons", "places-dots"]

const baseLayers: Array<LayerSpecification> = [
  { id: "water", type: "background", paint: { "background-color": C.water } },
  { id: "land", type: "fill", source: "atlas", "source-layer": "land", paint: { "fill-color": C.land, "fill-antialias": false } },
  {
    id: "cover",
    type: "fill",
    source: "atlas",
    "source-layer": "cover",
    paint: {
      "fill-color": ["match", ["get", "k"], "urban", C.urban, "vegetation", C.green, "sand", C.sand, "wetland", C.wetland, C.land],
      "fill-antialias": false
    }
  },
  {
    id: "coast",
    type: "line",
    source: "atlas",
    "source-layer": "land",
    paint: { "line-color": "#2f4b59", "line-width": ["interpolate", ["linear"], ["zoom"], 10, 0.7, 16, 1.6], "line-opacity": 0.9 }
  },
  { id: "paths", type: "line", source: "atlas", "source-layer": "paths", minzoom: 14, paint: { "line-color": C.path, "line-width": 1, "line-dasharray": [2, 2] } },
  {
    id: "roads-minor",
    type: "line",
    source: "atlas",
    "source-layer": "roads",
    filter: ["!=", ["get", "c"], "major"],
    layout: { "line-cap": "round", "line-join": "round" },
    paint: {
      "line-color": ["match", ["get", "c"], "track", "#3a3a30", C.minor],
      "line-width": ["interpolate", ["exponential", 1.6], ["zoom"], 12, 0.5, 15, 1.8, 18, 7]
    }
  },
  {
    id: "roads-major",
    type: "line",
    source: "atlas",
    "source-layer": "roads",
    filter: ["==", ["get", "c"], "major"],
    layout: { "line-cap": "round", "line-join": "round" },
    paint: { "line-color": C.road, "line-opacity": ["interpolate", ["linear"], ["zoom"], 10, 0.55, 13, 0.85], "line-width": ["interpolate", ["exponential", 1.6], ["zoom"], 9, 0.5, 12, 1.2, 15, 2.6, 18, 8] }
  },
  {
    id: "places-dots",
    type: "circle",
    source: "atlas",
    "source-layer": "places",
    minzoom: 12,
    filter: [">", ["get", "t"], 0],
    paint: {
      "circle-color": layerColor,
      "circle-radius": ["interpolate", ["linear"], ["zoom"], 12, 2.4, 14, 3.6, 16, 5.5, 19, 8],
      "circle-stroke-color": "#05090c",
      "circle-stroke-width": ["interpolate", ["linear"], ["zoom"], 12, 0.6, 16, 1.2],
      "circle-opacity": dotOpacity(1, []),
      "circle-stroke-opacity": dotOpacity(1, [])
    }
  },
  {
    id: "places-labels",
    type: "symbol",
    source: "atlas",
    "source-layer": "places",
    minzoom: 16,
    filter: [">", ["get", "t"], 0],
    layout: {
      "text-field": ["get", "n"],
      "text-font": FONT,
      "text-size": 11,
      "text-offset": [0, 0.9],
      "text-anchor": "top",
      "text-max-width": 9,
      "text-padding": 3
    },
    paint: { "text-color": "#cfd8de", "text-halo-color": "#05090c", "text-halo-width": 1.2 }
  },
  {
    id: "places-icons",
    type: "symbol",
    source: "atlas",
    "source-layer": "places",
    filter: ["==", ["get", "t"], 0],
    layout: {
      "icon-image": ["concat", ["get", "i"], "|", ["get", "l"]],
      "icon-size": ["interpolate", ["linear"], ["zoom"], 10, 0.78, 13, 1, 17, 1.15],
      "icon-padding": 1,
      "text-field": ["step", ["zoom"], "", 13.5, ["get", "n"]],
      "text-font": FONT,
      "text-size": 11,
      "text-offset": [0, 1.25],
      "text-anchor": "top",
      "text-optional": true,
      "text-max-width": 9
    },
    paint: { "text-color": "#f1f5f9", "text-halo-color": "#05090c", "text-halo-width": 1.4 }
  },
  {
    id: "area-labels",
    type: "symbol",
    source: "atlas",
    "source-layer": "labels",
    layout: {
      "text-field": ["get", "n"],
      "text-font": FONT,
      "text-transform": "uppercase",
      "text-letter-spacing": ["match", ["get", "k"], "city", 0.22, 0.14],
      "text-size": ["interpolate", ["linear"], ["zoom"], 10, ["match", ["get", "k"], "city", 13, 10], 14, ["match", ["get", "k"], "city", 18, "neighborhood", 12, 13]],
      "text-max-width": 8,
      "text-padding": 6,
      "symbol-sort-key": ["-", 10, ["get", "r"]]
    },
    paint: {
      "text-color": ["match", ["get", "k"], "city", "#efe6d2", "nature", "#8fb3a3", "#a9b8c2"],
      "text-halo-color": "#05090c",
      "text-halo-width": 1.6,
      "text-opacity": ["interpolate", ["linear"], ["zoom"], 15, 1, 16.5, 0.35]
    }
  }
]

const style: StyleSpecification = {
  version: 8,
  glyphs: `${origin}/fonts/{fontstack}/{range}.pbf`,
  sources: {
    atlas: {
      type: "vector",
      tiles: [`${origin}/tiles/{z}/{x}/{y}.pbf?v=${tiles.version}`],
      minzoom: tiles.minzoom,
      maxzoom: tiles.maxzoom,
      bounds: [...toLngLat({ x: TILE_BOUNDS.minX, y: TILE_BOUNDS.minY }), ...toLngLat({ x: TILE_BOUNDS.maxX, y: TILE_BOUNDS.maxY })]
    }
  },
  layers: baseLayers
}

const isPhone = () => globalThis.innerWidth < DESKTOP_MIN_WIDTH

/** Space beside the panel on desktop, above the sheet on phones; the same as the static shell's. */
const padding = () => ({ ...(isPhone() ? FIT_PADDING.phone : FIT_PADDING.desktop) })

/** Results and places open the phone sheet (60% of the screen), so camera moves aim above it. */
const focusPadding = () =>
  isPhone() ? { top: 64, right: 24, bottom: Math.round(globalThis.innerHeight * 0.6) + 16, left: 24 } : padding()

const islandBounds = new maplibregl.LngLatBounds(
  toLngLat({ x: SHELL_BOUNDS.minX, y: SHELL_BOUNDS.minY }),
  toLngLat({ x: SHELL_BOUNDS.maxX, y: SHELL_BOUNDS.maxY })
)

const featureCollection = (features: ReadonlyArray<GeoJSON.Feature>): GeoJSON.FeatureCollection => ({ type: "FeatureCollection", features: [...features] })

/**
 * The static island (`#shell`, under the app) shows until the live map has
 * drawn its first view; the map canvas stays transparent until then, then
 * fades in over it. Moving the map reveals it at once.
 */
const revealMap = (node: HTMLElement) => {
  if (!node.classList.contains("map-wait")) return
  node.classList.remove("map-wait")
  setTimeout(() => document.getElementById("shell")?.remove(), 600)
}

/** A small HUD tooltip: name, then category, in the layer's colour. */
const makeTip = (node: HTMLElement) => {
  const tip = document.createElement("div")
  tip.className = "atlas-tip"
  tip.setAttribute("role", "tooltip")
  node.appendChild(tip)
  let hideTimer: ReturnType<typeof setTimeout> | undefined
  const show = (feature: MapGeoJSONFeature, x: number, y: number, ttl?: number) => {
    const props = feature.properties
    const color = typeof props.color === "string" ? props.color : colors[String(props.l)] ?? "#e2e8f0"
    tip.replaceChildren()
    const name = document.createElement("b")
    name.textContent = String(props.n ?? props.name ?? "")
    tip.appendChild(name)
    const kind = props.cn ?? props.kind
    if (kind) {
      const sub = document.createElement("span")
      sub.textContent = String(kind)
      sub.style.color = color
      tip.appendChild(sub)
    }
    tip.style.setProperty("--tip-color", color)
    const left = Math.min(Math.max(x, 80), node.clientWidth - 80)
    tip.style.transform = `translate(${Math.round(left)}px, ${Math.round(y - 14)}px) translate(-50%, -100%)`
    tip.classList.add("on")
    clearTimeout(hideTimer)
    if (ttl) hideTimer = setTimeout(hide, ttl)
  }
  const hide = () => tip.classList.remove("on")
  return { show, hide }
}

const zoomButtons = (node: HTMLElement, map: maplibregl.Map) => {
  const box = document.createElement("div")
  box.className = "atlas-zoom"
  for (const [label, delta] of [["+", 1], ["−", -1]] as const) {
    const button = document.createElement("button")
    button.type = "button"
    button.textContent = label
    button.setAttribute("aria-label", delta > 0 ? "Zoom in" : "Zoom out")
    button.addEventListener("click", () => map.zoomTo(map.getZoom() + delta, { duration: 220 }))
    box.appendChild(button)
  }
  node.appendChild(box)
}

/**
 * MapLibre on the element: one vector tileset (basemap, area names, every
 * place by tier), highlighted results, the player's position and a route.
 * Hover shows a tooltip; clicks come back as events.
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
      found: Schema.Array(Schema.String)
    }
  },
  (node: HTMLElement, initial, changes) =>
    Stream.callback<MapEvent>(Effect.fnUntraced(function*(queue) {
      yield* Effect.promise(() => workerReady)
      node.classList.add("map-wait")
      const map = yield* Effect.acquireRelease(
        Effect.sync(() =>
          new maplibregl.Map({
            container: node,
            style,
            bounds: islandBounds,
            fitBoundsOptions: { padding: padding() },
            minZoom: 9,
            maxZoom: 19,
            maxBounds: [toLngLat({ x: -60000, y: -60000 }), toLngLat({ x: 60000, y: 60000 })],
            attributionControl: false,
            renderWorldCopies: false,
            dragRotate: false,
            pitchWithRotate: false,
            touchPitch: false,
            fadeDuration: 120,
            validateStyle: false,
            refreshExpiredTiles: false,
            pixelRatio: Math.min(globalThis.devicePixelRatio || 1, 2)
          })
        ),
        (map) => Effect.sync(() => map.remove())
      )
      // Reachable from the console and from browser tests.
      ;(globalThis as { __atlasMap?: maplibregl.Map }).__atlasMap = map
      map.touchZoomRotate.disableRotation()
      map.keyboard.disableRotation()
      zoomButtons(node, map)
      const tip = makeTip(node)

      const ratio = Math.min(globalThis.devicePixelRatio || 1, 2)
      // Blips are drawn on demand: `<glyph key>|<layer>`, coloured by the layer.
      map.setMissingStyleImageResolver((id) => {
        const [key, layer] = id.split("|")
        const glyph = key ? GLYPHS[key] : undefined
        const color = layer ? colors[layer] : undefined
        if (glyph && color && !map.hasImage(id)) map.addImage(id, blipImage(glyph, color, 24, ratio), { pixelRatio: ratio })
      })

      let current = initial
      const ready = new Promise<void>((resolve) => map.once("load", () => resolve()))
      map.once("idle", () => {
        performance.mark("map-idle")
        revealMap(node)
      })
      // Never leave the map hidden, whatever happens to the first load.
      setTimeout(() => revealMap(node), 6000)
      map.on("movestart", (event: { originalEvent?: unknown }) => {
        if (event.originalEvent) revealMap(node)
      })

      const apply = async (args: typeof initial, previous: typeof initial | undefined) => {
        await ready
        const visible = args.layers.length === 0 ? Object.keys(colors) : args.layers.filter((l) => l.visible).map((l) => l.id)
        const layersChanged = JSON.stringify(visible) !== JSON.stringify(previous ? (previous.layers.length === 0 ? Object.keys(colors) : previous.layers.filter((l) => l.visible).map((l) => l.id)) : null)
        if (layersChanged) {
          map.setFilter("places-dots", ["all", [">", ["get", "t"], 0], inLayers(visible)])
          map.setFilter("places-labels", ["all", [">", ["get", "t"], 0], inLayers(visible)])
          map.setFilter("places-icons", ["all", ["==", ["get", "t"], 0], inLayers(visible)])
        }
        if (!previous || previous.dim !== args.dim || previous.found !== args.found) {
          const fade = args.dim ? 0.3 : 1
          map.setPaintProperty("places-dots", "circle-opacity", dotOpacity(fade, args.found))
          map.setPaintProperty("places-dots", "circle-stroke-opacity", dotOpacity(fade, args.found))
          map.setPaintProperty("places-icons", "icon-opacity", args.dim ? 0.35 : 1)
          map.setLayoutProperty("places-labels", "visibility", args.dim ? "none" : "visible")
        }
        const setData = (id: string, data: GeoJSON.FeatureCollection) => void (map.getSource(id) as GeoJSONSource | undefined)?.setData(data)
        if (!previous || previous.markers !== args.markers) {
          setData("markers", featureCollection(args.markers.map((m) => ({
            type: "Feature",
            id: m.id,
            geometry: { type: "Point", coordinates: [...toLngLat(m)] },
            properties: { id: m.id, name: m.name, color: m.color }
          }))))
        }
        if (!previous || previous.me !== args.me) {
          setData("me", featureCollection(args.me ? [{ type: "Feature", geometry: { type: "Point", coordinates: [...toLngLat(args.me)] }, properties: {} }] : []))
        }
        if (!previous || previous.route !== args.route) {
          setData("route", featureCollection(args.route.length > 1
            ? [{ type: "Feature", geometry: { type: "LineString", coordinates: args.route.map(([x, y]) => [...toLngLat({ x, y })]) }, properties: {} }]
            : []))
        }
        const moved = args.focus && (!previous?.focus || previous.focus.x !== args.focus.x || previous.focus.y !== args.focus.y)
        if (moved && args.focus) {
          revealMap(node)
          map.flyTo({ center: toLngLat(args.focus), zoom: Math.max(map.getZoom(), 15), speed: 1.8, padding: focusPadding() })
        } else if (args.markers.length > 1 && JSON.stringify(args.markers.map((m) => m.id)) !== JSON.stringify(previous?.markers.map((m) => m.id))) {
          const bounds = new maplibregl.LngLatBounds()
          for (const m of args.markers) bounds.extend(toLngLat(m))
          if (args.me) bounds.extend(toLngLat(args.me))
          revealMap(node)
          map.fitBounds(bounds, { padding: focusPadding(), maxZoom: 15, duration: 700 })
        }
        if (args.route.length > 1 && previous?.route !== args.route && previous?.route.length !== args.route.length) {
          const bounds = new maplibregl.LngLatBounds()
          for (const [x, y] of args.route) bounds.extend(toLngLat({ x, y }))
          map.fitBounds(bounds, { padding: padding(), duration: 700 })
        }
      }

      map.once("load", () => {
        map.addSource("route", { type: "geojson", data: featureCollection([]) })
        map.addLayer({ id: "route-casing", type: "line", source: "route", layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": "#05090c", "line-width": 9 } })
        map.addLayer({ id: "route", type: "line", source: "route", layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": "#f472b6", "line-width": 5 } })
        map.addSource("markers", { type: "geojson", data: featureCollection([]) })
        map.addLayer({
          id: "markers-halo",
          type: "circle",
          source: "markers",
          paint: { "circle-color": ["get", "color"], "circle-radius": 17, "circle-opacity": 0.22, "circle-blur": 0.4 }
        })
        map.addLayer({
          id: "markers",
          type: "circle",
          source: "markers",
          paint: { "circle-color": ["get", "color"], "circle-radius": 8, "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 }
        })
        map.addLayer({
          id: "markers-labels",
          type: "symbol",
          source: "markers",
          layout: { "text-field": ["get", "name"], "text-size": 12, "text-offset": [0, 1.3], "text-anchor": "top", "text-font": FONT, "text-max-width": 10 },
          paint: { "text-color": "#ffffff", "text-halo-color": "#05090c", "text-halo-width": 1.6 }
        })
        map.addSource("me", { type: "geojson", data: featureCollection([]) })
        map.addLayer({ id: "me-halo", type: "circle", source: "me", paint: { "circle-color": "#38bdf8", "circle-opacity": 0.2, "circle-radius": 22 } })
        map.addLayer({ id: "me", type: "circle", source: "me", paint: { "circle-color": "#38bdf8", "circle-radius": 7, "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 } })
      })

      /** The place under a point, with some slack for fingers. */
      const placeAt = (point: maplibregl.Point, slack: number) => {
        const box: [maplibregl.PointLike, maplibregl.PointLike] = [[point.x - slack, point.y - slack], [point.x + slack, point.y + slack]]
        const layers = PLACE_LAYERS.filter((id) => map.getLayer(id))
        const hits = map.queryRenderedFeatures(box, { layers })
        if (hits.length <= 1) return hits[0]
        // Nearest to the pointer wins; results (markers) before everything else.
        const distance = (f: MapGeoJSONFeature) => {
          if (f.geometry.type !== "Point") return Infinity
          const p = map.project(f.geometry.coordinates as [number, number])
          return Math.hypot(p.x - point.x, p.y - point.y) - (f.layer.id === "markers" ? 100 : 0)
        }
        return hits.reduce((best, f) => (distance(f) < distance(best) ? f : best))
      }

      let hoverFrame = 0
      map.on("mousemove", (event: maplibregl.MapMouseEvent) => {
        if (hoverFrame) return
        hoverFrame = requestAnimationFrame(() => {
          hoverFrame = 0
          const hit = placeAt(event.point, 5)
          map.getCanvas().style.cursor = hit ? "pointer" : ""
          if (hit) tip.show(hit, event.point.x, event.point.y)
          else tip.hide()
        })
      })
      map.on("mouseout", () => tip.hide())
      map.on("movestart", () => tip.hide())

      map.on("click", (event: maplibregl.MapMouseEvent) => {
        const touch = (event.originalEvent as PointerEvent | undefined)?.pointerType === "touch" || isPhone()
        const hit = placeAt(event.point, touch ? 14 : 6)
        const { x, y } = fromLngLat(event.lngLat.lng, event.lngLat.lat)
        const id = hit ? hit.properties.id : undefined
        if (hit && typeof id === "string") {
          if (touch) tip.show(hit, event.point.x, event.point.y, 1600)
          Queue.offerUnsafe(queue, { _tag: "ClickedPlace", id, x: Math.round(x), y: Math.round(y) })
          return
        }
        Queue.offerUnsafe(queue, { _tag: "ClickedMap", x: Math.round(x), y: Math.round(y) })
      })

      void apply(current, undefined)
      yield* Stream.runForEach(changes, (args) =>
        Effect.sync(() => {
          const previous = current
          current = args
          void apply(args, previous)
        })).pipe(Effect.forkScoped)
    }))
)
