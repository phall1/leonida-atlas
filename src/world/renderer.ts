/**
 * The world's renderer for effect-three: three's `WebGPURenderer` (WebGPU, or
 * its WebGL 2 backend), a post pipeline of bloom, a filmic grade and a
 * vignette, and a hook that lets the world stream and fit the camera's near
 * and far planes before every frame. It implements effect-three's
 * `RendererFactory`, so the scene, its camera and its lifetime stay effect-three's.
 */
import type { RendererFactory, RenderSettings, SceneRenderer } from "@opsydyn/effect-three"
import { ACESFilmicToneMapping, type Camera, PerspectiveCamera, type Scene, SRGBColorSpace } from "three"
import { bloom } from "three/addons/tsl/display/BloomNode.js"
import { dot, float, mix, pass, screenUV, smoothstep, uniform, vec3, vec4 } from "three/tsl"
import { RenderPipeline, WebGPURenderer } from "three/webgpu"

export type FrameHook = (camera: Camera, size: { readonly width: number; readonly height: number }) => void

export type RendererInfo = {
  backend: "webgpu" | "webgl2" | "unknown"
  frameMs: number
  fps: number
  firstFrameAt: number | undefined
  triangles: number
  calls: number
}

/** Live numbers about the renderer, for the HUD and for headless checks (`window.__world`). */
export const info: RendererInfo = { backend: "unknown", frameMs: 0, fps: 0, firstFrameAt: undefined, triangles: 0, calls: 0 }

/** Bloom strength, raised at night when the city lights come on. */
export const glow = uniform(0.35)

export const worldRendererFactory = (canvas: HTMLCanvasElement, hook: FrameHook, options: { readonly samples?: number } = {}): RendererFactory => ({
  create: (): SceneRenderer => {
    const renderer = new WebGPURenderer({ canvas, antialias: false, alpha: false, powerPreference: "high-performance" })
    renderer.outputColorSpace = SRGBColorSpace
    renderer.toneMapping = ACESFilmicToneMapping
    let pipeline: RenderPipeline | undefined
    let drawn: Camera | undefined
    let pixelRatio = 1
    let resolution = 1
    let last = 0
    const size = { width: 1, height: 1 }
    const build = (scene: Scene, camera: Camera) => {
      pipeline?.dispose()
      const scenePass = pass(scene, camera, { samples: options.samples ?? 4 })
      const color = scenePass.getTextureNode("output")
      const glowing = bloom(color, 0.35, 0.55, 0.82)
      glowing.strength = glow
      const hdr = color.rgb.add(glowing.rgb)
      // A gentle filmic grade: cool shadows, warm highlights, a soft vignette.
      const luma = dot(hdr, vec3(0.2126, 0.7152, 0.0722))
      const graded = mix(hdr.mul(vec3(0.94, 1.0, 1.07)), hdr.mul(vec3(1.06, 1.0, 0.93)), smoothstep(0.05, 0.6, luma))
      const centred = screenUV.sub(0.5)
      const vignette = float(1).sub(dot(centred, centred).mul(0.55))
      pipeline = new RenderPipeline(renderer, vec4(graded.mul(vignette), 1))
      drawn = camera
    }
    return {
      ready: async () => {
        await renderer.init()
        const backend = (renderer.backend as { isWebGPUBackend?: boolean }).isWebGPUBackend
        info.backend = backend ? "webgpu" : "webgl2"
      },
      render: (scene, camera) => {
        const now = performance.now()
        if (last > 0) {
          const dt = now - last
          info.frameMs = info.frameMs * 0.9 + dt * 0.1
          info.fps = 1000 / Math.max(1, info.frameMs)
        }
        last = now
        hook(camera, size)
        if (camera instanceof PerspectiveCamera) camera.updateProjectionMatrix()
        if (!pipeline || drawn !== camera) build(scene, camera)
        pipeline!.render()
        info.firstFrameAt ??= now
        info.triangles = renderer.info.render.triangles
        info.calls = renderer.info.render.drawCalls
      },
      createTarget: () => {
        throw new Error("render textures are not used by the world")
      },
      createEnvironment: () => {
        throw new Error("environments are not used by the world")
      },
      configure: (settings: RenderSettings) => {
        renderer.toneMappingExposure = settings.exposure
        resolution = settings.resolution
        renderer.setPixelRatio(pixelRatio * resolution)
      },
      setViewport: (viewport) => {
        pixelRatio = viewport.pixelRatio
        size.width = viewport.width
        size.height = viewport.height
        renderer.setPixelRatio(pixelRatio * resolution)
        renderer.setSize(viewport.width, viewport.height, false)
      },
      memory: () => ({ geometries: renderer.info.memory.geometries, textures: renderer.info.memory.textures }),
      dispose: () => {
        pipeline?.dispose()
        void renderer.dispose()
      }
    }
  }
})
