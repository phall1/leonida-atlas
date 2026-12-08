/**
 * Entry point of /3d/: loads the manifest, creates the streaming world and
 * its labels, wires the renderer's frame hook, lends the world to effect-three
 * and mounts the app.
 */
import "./world.css"
import { Effect, Layer } from "effect"
import { BrowserHost } from "effect/ui/html"
import { PerspectiveCamera } from "three"
import { lend, WorldApp } from "./App.ts"
import { DRONE_CLEARANCE } from "./camera.ts"
import { Labels } from "./labels.ts"
import { glow, info, worldRendererFactory } from "./renderer.ts"
import { applySun } from "./shading.ts"
import { stage } from "./stage.ts"
import { fetchManifest } from "./stream.ts"
import { sunState } from "./sun.ts"
import { World } from "./World.ts"

const BASE = "/3d"
const started = performance.now()

const fail = (message: string) => {
  const veil = document.querySelector(".boot")
  if (veil) veil.textContent = message
}

const boot = async () => {
  const manifest = await fetchManifest(BASE)
  const world = new World(manifest, BASE)
  const labels = new Labels(manifest, BASE)
  // Phones refine a little less eagerly: fewer tiles, steadier frames.
  if (matchMedia("(pointer: coarse)").matches) world.detail = 1.45
  stage.world = world
  stage.labels = labels
  world.onFirstDraw = () => {
    stage.ready = true
    ;(window as unknown as { __world: { firstDrawMs?: number } }).__world.firstDrawMs = performance.now() - started
    const boot = document.querySelector<HTMLElement>(".boot")
    if (boot) {
      boot.style.opacity = "0"
      setTimeout(() => boot.remove(), 600)
    }
  }
  let sunHours = Number.NaN
  let sun = sunState(stage.hours)
  stage.rendererFor = (canvas) =>
    worldRendererFactory(canvas, (camera, size) => {
      if (!(camera instanceof PerspectiveCamera)) return
      stage.camera = camera
      // Never below the ground, and depth planes that fit the altitude.
      const ground = world.groundAt(camera.position.x, camera.position.z)
      if (camera.position.y < ground + DRONE_CLEARANCE) camera.position.y = ground + DRONE_CLEARANCE
      const altitude = Math.max(1, camera.position.y - Math.max(0, ground))
      camera.near = Math.min(400, Math.max(0.5, altitude * 0.06))
      camera.far = Math.min(320000, 40000 + altitude * 9)
      camera.updateProjectionMatrix()
      if (sunHours !== stage.hours) {
        sunHours = stage.hours
        sun = sunState(stage.hours)
      }
      applySun(sun, performance.now() / 1000)
      glow.value = 0.18 + sun.night * 0.55 + sun.golden * 0.1
      world.update(camera)
      labels.update(camera, size.width, size.height, altitude)
    })
  lend(world)
  ;(window as unknown as { __world: unknown }).__world = { info, stage, firstDrawMs: undefined }
  const host = document.getElementById("world")
  if (!host) throw new Error("no #world element")
  BrowserHost.mount(WorldApp, {}, host).pipe(Layer.launch, Effect.runFork)
}

boot().catch((error: unknown) => fail(`The world could not load: ${String(error)}`))
