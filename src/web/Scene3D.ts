/**
 * The 3D view, drawn with effect-three: every place with a known height at
 * that height (doubled, so relief reads), over the coastline and the road
 * network at road level. Loaded in its own chunk with `Component.lazy`.
 */
import * as EffectThreeUi from "@opsydyn/effect-three-foldkit"
import { line, orbit, perspectiveCamera, points, scene, SceneSchema, type SceneNode, type Vec3 } from "@opsydyn/effect-three"
import { Effect, Schema } from "effect"
import { Command, UiSchema } from "effect/ui"
import { Html } from "effect/ui/html"

type Scene3dData = {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly color: string }>
  readonly coast: ReadonlyArray<number>
  readonly major: ReadonlyArray<number>
  readonly minor: ReadonlyArray<number>
  readonly places: ReadonlyArray<number>
  readonly placeLayers: ReadonlyArray<number>
}

const triples = (flat: ReadonlyArray<number>): Array<Vec3> => {
  const out: Array<Vec3> = []
  for (let i = 0; i < flat.length; i += 3) out.push([flat[i]!, flat[i + 1]!, flat[i + 2]!])
  return out
}

const rgb = (hex: string) => Number.parseInt(hex.slice(1), 16)

/**
 * The scene's nodes, built once per layer selection. They are kept out of the
 * Model (tens of thousands of vertices) and reused by reference, so the
 * reconciler skips them when only the camera moves.
 */
let data: Scene3dData | null = null
const nodeCache = new Map<string, ReadonlyArray<SceneNode>>()

const nodesFor = (hidden: ReadonlyArray<string>): ReadonlyArray<SceneNode> => {
  if (!data) return []
  const key = [...hidden].sort().join(",")
  const cached = nodeCache.get(key)
  if (cached) return cached
  const colors = data.layers.map((l) => rgb(l.color))
  const shown = new Set(data.layers.map((l, i) => (hidden.includes(l.id) ? -1 : i)))
  const positions: Array<Vec3> = []
  const pointColors: Array<number> = []
  data.placeLayers.forEach((layer, i) => {
    if (!shown.has(layer)) return
    positions.push([data!.places[i * 3]!, data!.places[i * 3 + 1]!, data!.places[i * 3 + 2]!])
    pointColors.push(colors[layer]!)
  })
  const nodes: ReadonlyArray<SceneNode> = [
    line({ key: "coast", points: triples(data.coast), segments: true, color: 0x5b7d6a, opacity: 0.8, transparent: true }),
    line({ key: "minor", points: triples(data.minor), segments: true, color: 0x51606e, opacity: 0.5, transparent: true }),
    line({ key: "major", points: triples(data.major), segments: true, color: 0xd9a84e, width: 1.5 }),
    points({ key: "places", positions, colors: pointColors, size: 3, sizeAttenuation: false })
  ]
  nodeCache.set(key, nodes)
  return nodes
}

const environment = EffectThreeUi.makeEnvironment(window)
const sceneMount = EffectThreeUi.makeSceneMount(environment)

const startCamera = perspectiveCamera({ fov: 45, near: 1, far: 4000, position: [0, 260, 260], lookAt: [0, 0, 0], damping: 0.12 })

const Scene3DMessage = UiSchema.TaggedEnum({
  LoadedScene: {},
  FailedScene: { reason: Schema.String },
  Gestured: { gesture: SceneSchema.Gesture },
  ResetCamera: {},
  Lifecycle: { lifecycle: EffectThreeUi.SceneLifecycle }
})

const LoadScene = Command.make("atlas/LoadScene3d", {}, () =>
  Effect.tryPromise(async () => {
    if (data) return
    const response = await fetch("/data/scene3d.json")
    if (!response.ok) throw new Error(`HTTP ${response.status}`)
    data = (await response.json()) as Scene3dData
  }).pipe(Effect.match({
    onSuccess: () => Scene3DMessage.LoadedScene(),
    onFailure: (error) => Scene3DMessage.FailedScene({ reason: String(error.cause) })
  })))

export const Scene3D = Html.component({
  name: "Scene3D",
  props: Schema.Struct({ hidden: Schema.Array(Schema.String) }),
  model: Schema.Struct({
    camera: SceneSchema.Camera,
    loaded: Schema.Boolean,
    error: Schema.NullOr(Schema.String)
  }),
  message: Scene3DMessage
}).make({
  init: ($) =>
    $.set({ camera: startCamera, loaded: data !== null, error: null }).run(LoadScene.make()),
  update: {
    LoadedScene: ($) => $.evolve({ loaded: true }),
    FailedScene: ($, { reason }) => $.evolve({ error: reason }),
    Gestured: ($, { gesture }) => $.evolve({ camera: (camera) => orbit(camera, gesture) }),
    ResetCamera: ($) => $.evolve({ camera: startCamera }),
    Lifecycle: ($, { lifecycle }) => (lifecycle._tag === "FailedScene" ? $.evolve({ error: lifecycle.reason }) : $.model)
  },
  view: (h, model) =>
    h.div.class("absolute inset-0 z-[4] bg-[#0a1822]").children(
      EffectThreeUi.view({
        scene: scene({
          camera: model.camera,
          gestures: "scene",
          children: model.loaded ? nodesFor(h.props.hidden) : []
        }),
        mount: sceneMount,
        className: "absolute inset-0 h-full w-full touch-none",
        onLifecycle: (lifecycle) => Scene3DMessage.Lifecycle({ lifecycle }),
        onGesture: (gesture) => Scene3DMessage.Gestured({ gesture })
      }, h),
      h.div.class("pointer-events-none absolute bottom-24 right-3 rounded-lg bg-slate-950/70 px-3 py-2 text-xs text-slate-300 sm:bottom-3").children(
        model.error ? `3D view failed: ${model.error}` : model.loaded ? "Drag to orbit · right-drag to pan · scroll to zoom · height ×2" : "Loading 3D…"
      ),
      h.button.class("absolute right-14 top-3 h-9 rounded-[10px] bg-slate-900/90 px-3 py-2 text-xs text-slate-200 ring-1 ring-white/10 hover:bg-slate-800")
        .attr("type", "button")
        .on("click", Scene3DMessage.ResetCamera())
        .children("Reset view")
    )
})
