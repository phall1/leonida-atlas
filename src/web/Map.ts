import * as maplibregl from "maplibre-gl"
import type { GeoJSONSource, MapLayerMouseEvent, StyleSpecification } from "maplibre-gl"
import "maplibre-gl/dist/maplibre-gl.css"
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url"
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { fromLngLat, toLngLat } from "../domain/World.ts"

/** What the map reports back to the app. */
export type MapEvent =
  | { readonly _tag: "ClickedPlace"; readonly id: string; readonly x: number; readonly y: number }
  | { readonly _tag: "ClickedMap"; readonly x: number; readonly y: number }

const Point = Schema.Struct({ x: Schema.Finite, y: Schema.Finite })
const MapLayer = Schema.Struct({ id: Schema.String, color: Schema.String, dense: Schema.Boolean, visible: Schema.Boolean })
const Marker = Schema.Struct({ id: Schema.String, name: Schema.String, x: Schema.Finite, y: Schema.Finite, color: Schema.String })

// Bundlers move maplibre-gl away from its worker file; point at the copied asset.
maplibregl.setWorkerUrl(workerUrl)

const WATER = "#0b1d2a"
const LAND = "#16232b"

const style: StyleSpecification = {
  version: 8,
  glyphs: "https://demotiles.maplibre.org/font/{fontstack}/{range}.pbf",
  sources: {
    land: { type: "geojson", data: "/basemap/land.geojson" },
    landcover: { type: "geojson", data: "/basemap/landcover.geojson" },
    roads: { type: "geojson", data: "/basemap/roads.geojson" },
    paths: { type: "geojson", data: "/basemap/paths.geojson" }
  },
  layers: [
    { id: "water", type: "background", paint: { "background-color": WATER } },
    { id: "land", type: "fill", source: "land", paint: { "fill-color": LAND } },
    {
      id: "landcover",
      type: "fill",
      source: "landcover",
      paint: {
        "fill-color": ["match", ["get", "kind"], "urban", "#1d2b36", "vegetation", "#183326", "sand", "#3a3527", "wetland", "#173430", LAND],
        "fill-opacity": 0.9
      }
    },
    { id: "paths", type: "line", source: "paths", minzoom: 13, paint: { "line-color": "#3c4d56", "line-width": 1, "line-dasharray": [2, 2] } },
    {
      id: "roads-minor",
      type: "line",
      source: "roads",
      filter: ["!=", ["get", "class"], "major"],
      layout: { "line-cap": "round", "line-join": "round" },
      paint: {
        "line-color": ["match", ["get", "class"], "track", "#4a4537", "#45555f"],
        "line-width": ["interpolate", ["exponential", 1.5], ["zoom"], 10, 0.4, 14, 1.6, 18, 5]
      }
    },
    {
      id: "roads-major",
      type: "line",
      source: "roads",
      filter: ["==", ["get", "class"], "major"],
      layout: { "line-cap": "round", "line-join": "round" },
      paint: { "line-color": "#c9a15a", "line-opacity": 0.85, "line-width": ["interpolate", ["exponential", 1.5], ["zoom"], 9, 0.6, 14, 2.2, 18, 7] }
    }
  ]
}

const centre = toLngLat({ x: -3000, y: 1000 })

const loadLayer = async (map: maplibregl.Map, layer: typeof MapLayer.Type) => {
  const source = `places-${layer.id}`
  if (map.getSource(source)) return
  const response = await fetch(`/api/layers/${layer.id}/features`)
  if (!response.ok) return
  map.addSource(source, {
    type: "geojson",
    data: await response.json(),
    ...(layer.dense ? { cluster: true, clusterRadius: 40, clusterMaxZoom: 14 } : {})
  })
  const visibility = layer.visible ? "visible" : "none"
  if (layer.dense) {
    map.addLayer({
      id: `${source}-clusters`,
      type: "circle",
      source,
      filter: ["has", "point_count"],
      layout: { visibility },
      paint: {
        "circle-color": layer.color,
        "circle-opacity": 0.35,
        "circle-stroke-color": layer.color,
        "circle-stroke-width": 1,
        "circle-radius": ["step", ["get", "point_count"], 9, 25, 13, 150, 18]
      }
    })
    map.addLayer({
      id: `${source}-count`,
      type: "symbol",
      source,
      filter: ["has", "point_count"],
      layout: { visibility, "text-field": ["get", "point_count_abbreviated"], "text-size": 10, "text-font": ["Open Sans Semibold"] },
      paint: { "text-color": "#e8eef2" }
    })
  }
  map.addLayer({
    id: `${source}-points`,
    type: "circle",
    source,
    ...(layer.dense ? { filter: ["!", ["has", "point_count"]] as maplibregl.FilterSpecification } : {}),
    layout: { visibility },
    paint: {
      "circle-color": layer.color,
      "circle-radius": ["interpolate", ["linear"], ["zoom"], 9, 1.8, 12, 3.5, 15, 6, 18, 9],
      "circle-stroke-color": "#0b1218",
      "circle-stroke-width": 1
    }
  })
  map.addLayer({
    id: `${source}-labels`,
    type: "symbol",
    source,
    minzoom: 15,
    ...(layer.dense ? { filter: ["!", ["has", "point_count"]] as maplibregl.FilterSpecification } : {}),
    layout: { visibility, "text-field": ["get", "name"], "text-size": 11, "text-offset": [0, 1.1], "text-anchor": "top", "text-font": ["Open Sans Regular"] },
    paint: { "text-color": "#d6e0e6", "text-halo-color": "#0b1218", "text-halo-width": 1.2 }
  })
}

const setVisible = (map: maplibregl.Map, layer: typeof MapLayer.Type) => {
  for (const suffix of ["clusters", "count", "points", "labels"]) {
    const id = `places-${layer.id}-${suffix}`
    if (map.getLayer(id)) map.setLayoutProperty(id, "visibility", layer.visible ? "visible" : "none")
  }
}

/** Keep fitted results clear of the panel: beside it on desktop, above the sheet on phones. */
const padding = () =>
  globalThis.innerWidth < 640
    ? { top: 40, bottom: Math.round(globalThis.innerHeight * 0.3), left: 30, right: 30 }
    : { top: 80, bottom: 80, left: 440, right: 80 }

const featureCollection = (features: ReadonlyArray<GeoJSON.Feature>): GeoJSON.FeatureCollection => ({ type: "FeatureCollection", features: [...features] })

/**
 * MapLibre on the element: the vector basemap, every place layer, highlighted
 * results, the player's position and a route. Clicks come back as events.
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
      route: Schema.Array(Schema.Tuple([Schema.Finite, Schema.Finite]))
    }
  },
  (node: HTMLElement, initial, changes) =>
    Stream.callback<MapEvent>(Effect.fnUntraced(function*(queue) {
      const map = yield* Effect.acquireRelease(
        Effect.sync(() =>
          new maplibregl.Map({
            container: node,
            style,
            center: centre,
            zoom: 10.6,
            minZoom: 9,
            maxZoom: 19,
            attributionControl: { compact: true, customAttribution: "Data: GTAVIMap, gtadb.org (CC BY 4.0), DurtyFree, gta6help · Fan project, not affiliated with Rockstar Games" },
            maxBounds: [toLngLat({ x: -14000, y: -12000 }), toLngLat({ x: 8000, y: 13000 })]
          })
        ),
        (map) => Effect.sync(() => map.remove())
      )
      map.addControl(new maplibregl.NavigationControl({ visualizePitch: true }), "top-right")
      map.addControl(new maplibregl.ScaleControl({ unit: "metric" }), "bottom-left")

      let current = initial
      const ready = new Promise<void>((resolve) => map.once("load", () => resolve()))

      const apply = async (args: typeof initial, previous: typeof initial | undefined) => {
        await ready
        for (const layer of args.layers) {
          if (layer.visible) await loadLayer(map, layer)
          setVisible(map, layer)
          const points = `places-${layer.id}-points`
          if (map.getLayer(points)) {
            map.setPaintProperty(points, "circle-opacity", args.dim ? 0.18 : 1)
            map.setPaintProperty(points, "circle-stroke-opacity", args.dim ? 0.18 : 1)
            map.setLayoutProperty(`places-${layer.id}-labels`, "visibility", args.dim || !layer.visible ? "none" : "visible")
          }
        }
        const setData = (id: string, data: GeoJSON.FeatureCollection) => void (map.getSource(id) as GeoJSONSource | undefined)?.setData(data)
        setData("markers", featureCollection(args.markers.map((m) => ({
          type: "Feature",
          id: m.id,
          geometry: { type: "Point", coordinates: [...toLngLat(m)] },
          properties: { id: m.id, name: m.name, color: m.color }
        }))))
        setData("me", featureCollection(args.me ? [{ type: "Feature", geometry: { type: "Point", coordinates: [...toLngLat(args.me)] }, properties: {} }] : []))
        setData("route", featureCollection(args.route.length > 1
          ? [{ type: "Feature", geometry: { type: "LineString", coordinates: args.route.map(([x, y]) => [...toLngLat({ x, y })]) }, properties: {} }]
          : []))
        const moved = args.focus && (!previous?.focus || previous.focus.x !== args.focus.x || previous.focus.y !== args.focus.y)
        if (moved && args.focus) map.flyTo({ center: toLngLat(args.focus), zoom: Math.max(map.getZoom(), 15), speed: 1.6, padding: padding() })
        else if (args.markers.length > 1 && JSON.stringify(args.markers.map((m) => m.id)) !== JSON.stringify(previous?.markers.map((m) => m.id))) {
          const bounds = new maplibregl.LngLatBounds()
          for (const m of args.markers) bounds.extend(toLngLat(m))
          if (args.me) bounds.extend(toLngLat(args.me))
          map.fitBounds(bounds, { padding: padding(), maxZoom: 15, duration: 900 })
        }
        if (args.route.length > 1 && previous?.route !== args.route && previous?.route.length !== args.route.length) {
          const bounds = new maplibregl.LngLatBounds()
          for (const [x, y] of args.route) bounds.extend(toLngLat({ x, y }))
          map.fitBounds(bounds, { padding: padding(), duration: 900 })
        }
      }

      map.once("load", () => {
        map.addSource("route", { type: "geojson", data: featureCollection([]) })
        map.addLayer({ id: "route-casing", type: "line", source: "route", layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": "#0b1218", "line-width": 9 } })
        map.addLayer({ id: "route", type: "line", source: "route", layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": "#f472b6", "line-width": 5 } })
        map.addSource("markers", { type: "geojson", data: featureCollection([]) })
        map.addLayer({
          id: "markers",
          type: "circle",
          source: "markers",
          paint: { "circle-color": ["get", "color"], "circle-radius": 9, "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 }
        })
        map.addLayer({
          id: "markers-labels",
          type: "symbol",
          source: "markers",
          layout: { "text-field": ["get", "name"], "text-size": 12, "text-offset": [0, 1.3], "text-anchor": "top", "text-font": ["Open Sans Semibold"] },
          paint: { "text-color": "#ffffff", "text-halo-color": "#0b1218", "text-halo-width": 1.5 }
        })
        map.addSource("me", { type: "geojson", data: featureCollection([]) })
        map.addLayer({ id: "me-halo", type: "circle", source: "me", paint: { "circle-color": "#38bdf8", "circle-opacity": 0.2, "circle-radius": 22 } })
        map.addLayer({ id: "me", type: "circle", source: "me", paint: { "circle-color": "#38bdf8", "circle-radius": 7, "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 } })
      })

      map.on("click", (event: maplibregl.MapMouseEvent) => {
        const hits = map.queryRenderedFeatures(event.point).filter((f) => f.layer.id === "markers" || f.layer.id.endsWith("-points") || f.layer.id.endsWith("-clusters"))
        const hit = hits[0]
        if (hit?.layer.id.endsWith("-clusters")) {
          const source = map.getSource(hit.layer.source) as GeoJSONSource
          void source.getClusterExpansionZoom(hit.properties.cluster_id as number).then((zoom) =>
            map.easeTo({ center: (hit.geometry as GeoJSON.Point).coordinates as [number, number], zoom })
          )
          return
        }
        const { x, y } = fromLngLat(event.lngLat.lng, event.lngLat.lat)
        if (hit && typeof hit.properties.id === "string") {
          Queue.offerUnsafe(queue, { _tag: "ClickedPlace", id: hit.properties.id, x: Math.round(x), y: Math.round(y) })
          return
        }
        Queue.offerUnsafe(queue, { _tag: "ClickedMap", x: Math.round(x), y: Math.round(y) })
      })
      for (const id of ["markers"]) {
        map.on("mouseenter", id, () => (map.getCanvas().style.cursor = "pointer"))
        map.on("mouseleave", id, () => (map.getCanvas().style.cursor = ""))
      }
      map.on("mousemove", (event: MapLayerMouseEvent) => {
        const over = map.queryRenderedFeatures(event.point).some((f) => f.layer.id === "markers" || f.layer.id.endsWith("-points") || f.layer.id.endsWith("-clusters"))
        map.getCanvas().style.cursor = over ? "pointer" : ""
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
