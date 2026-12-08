/**
 * What the frame loop, the gesture layer and the app share outside the Model:
 * the camera effect-three renders through, the streaming world and the label
 * layer. Written by the entry point and the renderer's frame hook; read by
 * gestures and Commands.
 */
import type { RendererFactory } from "@opsydyn/effect-three"
import type { PerspectiveCamera } from "three"
import type { Labels } from "./labels.ts"
import type { World } from "./World.ts"

export const stage: {
  camera: PerspectiveCamera | undefined
  world: World | undefined
  labels: Labels | undefined
  hours: number
  /** Drone mode: the gestures look and fly instead of orbiting (the Model's `drone`, mirrored by the view). */
  drone: boolean
  /** True once the first tiles are on screen. */
  ready: boolean
  /** The renderer factory for a canvas, set by the entry point. */
  rendererFor: (canvas: HTMLCanvasElement) => RendererFactory
} = {
  camera: undefined,
  world: undefined,
  labels: undefined,
  hours: 18.5,
  drone: false,
  ready: false,
  rendererFor: () => {
    throw new Error("the world renderer is not set up")
  }
}
