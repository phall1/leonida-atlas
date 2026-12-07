/**
 * Map gestures as an Effect UI mount: one finger drags the ground, two pinch,
 * twist and tilt, a double tap flies in, a tap opens a place; the mouse wheel
 * zooms at the cursor, a right drag turns and tilts, and WASD/QE/RF fly.
 * Each gesture is measured against the rendered camera and the ground, and
 * reported as a world-space intent for the Model's pure camera functions.
 */
import { Effect, Queue, Stream } from "effect"
import { Mount } from "effect/ui"
import { Plane, Raycaster, Vector2, Vector3 } from "three"
import { stage } from "./stage.ts"

export type Intent =
  | { readonly _tag: "Pan"; readonly from: readonly [number, number]; readonly to: readonly [number, number] }
  | { readonly _tag: "Zoom"; readonly factor: number; readonly anchor: readonly [number, number, number] | undefined }
  | { readonly _tag: "Turn"; readonly heading: number; readonly pitch: number }
  | { readonly _tag: "Fling"; readonly vx: number; readonly vz: number }
  | { readonly _tag: "FlyIn"; readonly anchor: readonly [number, number, number] }
  | { readonly _tag: "Tap"; readonly id: string | null }
  | { readonly _tag: "Fly"; readonly forward: number; readonly right: number; readonly up: number; readonly turn: number }

const raycaster = new Raycaster()
const ndc = new Vector2()
const plane = new Plane(new Vector3(0, 1, 0), 0)
const hit = new Vector3()

/** Where the ray under client point (x, y) meets the horizontal plane at `height`. */
const groundPoint = (node: HTMLElement, x: number, y: number, height: number): [number, number, number] | undefined => {
  const camera = stage.camera
  if (!camera) return undefined
  const box = node.getBoundingClientRect()
  ndc.set(((x - box.left) / box.width) * 2 - 1, -((y - box.top) / box.height) * 2 + 1)
  raycaster.setFromCamera(ndc, camera)
  plane.constant = -height
  const p = raycaster.ray.intersectPlane(plane, hit)
  if (!p) return undefined
  // Very far hits (near the horizon) make gestures jump: cap them.
  if (p.distanceTo(camera.position) > 60000) return undefined
  return [p.x, p.y, p.z]
}

/** The ground point under (x, y): a first guess on the plane, refined once with the terrain there. */
const pickGround = (node: HTMLElement, x: number, y: number) => {
  const first = groundPoint(node, x, y, 0)
  if (!first || !stage.world) return first
  const h = stage.world.groundAt(first[0], first[2])
  return groundPoint(node, x, y, h) ?? first
}

type Pointer = { x: number; y: number; startX: number; startY: number; at: number }

export const WorldControls = Mount.makeStream("WorldControls", {}, (node: HTMLElement) =>
  Stream.callback<Intent>((queue) =>
    Effect.acquireRelease(
      Effect.sync(() => {
        const send = (intent: Intent) => Queue.offerUnsafe(queue, intent)
        const pointers = new Map<number, Pointer>()
        let anchorHeight = 0
        let velocity: [number, number] = [0, 0]
        let lastMove = 0
        let lastTap = 0
        let lastTapX = 0
        let lastTapY = 0
        let turning = false
        let twoFinger: { dist: number; angle: number; cx: number; cy: number } | undefined
        const keys = new Set<string>()
        let raf = 0

        const two = () => {
          const [a, b] = [...pointers.values()] as [Pointer, Pointer]
          return {
            dist: Math.hypot(a.x - b.x, a.y - b.y),
            angle: Math.atan2(b.y - a.y, b.x - a.x),
            cx: (a.x + b.x) / 2,
            cy: (a.y + b.y) / 2
          }
        }

        const down = (e: PointerEvent) => {
          node.setPointerCapture(e.pointerId)
          pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, startX: e.clientX, startY: e.clientY, at: performance.now() })
          velocity = [0, 0]
          turning = e.button === 2 || e.ctrlKey || e.shiftKey || e.altKey
          const under = pickGround(node, e.clientX, e.clientY)
          anchorHeight = under?.[1] ?? 0
          twoFinger = pointers.size === 2 ? two() : undefined
        }

        const move = (e: PointerEvent) => {
          const p = pointers.get(e.pointerId)
          if (!p) return
          const px = p.x
          const py = p.y
          p.x = e.clientX
          p.y = e.clientY
          if (pointers.size === 1) {
            if (turning) {
              send({ _tag: "Turn", heading: -((e.clientX - px) / node.clientWidth) * Math.PI * 1.2, pitch: ((e.clientY - py) / node.clientHeight) * 1.6 })
              return
            }
            const from = groundPoint(node, px, py, anchorHeight)
            const to = groundPoint(node, e.clientX, e.clientY, anchorHeight)
            if (!from || !to) return
            send({ _tag: "Pan", from: [from[0], from[2]], to: [to[0], to[2]] })
            const now = performance.now()
            const dt = Math.max(1, now - lastMove) / 1000
            lastMove = now
            const k = 0.35
            velocity = [velocity[0] * (1 - k) + ((from[0] - to[0]) / dt) * k, velocity[1] * (1 - k) + ((from[2] - to[2]) / dt) * k]
            return
          }
          if (pointers.size === 2 && twoFinger) {
            const next = two()
            const factor = twoFinger.dist / Math.max(1, next.dist)
            const anchor = pickGround(node, next.cx, next.cy)
            if (Math.abs(1 - factor) > 0.002) send({ _tag: "Zoom", factor, anchor })
            let dAngle = next.angle - twoFinger.angle
            if (dAngle > Math.PI) dAngle -= 2 * Math.PI
            if (dAngle < -Math.PI) dAngle += 2 * Math.PI
            const [a, b] = [...pointers.values()] as [Pointer, Pointer]
            const sameWay = Math.sign(a.y - a.startY) === Math.sign(b.y - b.startY)
            const dy = next.cy - twoFinger.cy
            const parallel = sameWay && Math.abs(next.dist - twoFinger.dist) < 4 && Math.abs(dy) > Math.abs(next.cx - twoFinger.cx)
            if (parallel) send({ _tag: "Turn", heading: 0, pitch: (dy / node.clientHeight) * 2.2 })
            else {
              if (Math.abs(dAngle) > 0.001) send({ _tag: "Turn", heading: -dAngle, pitch: 0 })
              const from = groundPoint(node, twoFinger.cx, twoFinger.cy, anchorHeight)
              const to = groundPoint(node, next.cx, next.cy, anchorHeight)
              if (from && to) send({ _tag: "Pan", from: [from[0], from[2]], to: [to[0], to[2]] })
            }
            twoFinger = next
          }
        }

        const up = (e: PointerEvent) => {
          const p = pointers.get(e.pointerId)
          pointers.delete(e.pointerId)
          if (!p) return
          const now = performance.now()
          const still = Math.hypot(p.x - p.startX, p.y - p.startY) < 8 && now - p.at < 350
          if (pointers.size === 1) {
            // Lifting one of two fingers: carry on dragging with the other from where it is.
            twoFinger = undefined
            return
          }
          if (still && pointers.size === 0 && !turning) {
            const double = now - lastTap < 320 && Math.hypot(e.clientX - lastTapX, e.clientY - lastTapY) < 30
            lastTap = double ? 0 : now
            lastTapX = e.clientX
            lastTapY = e.clientY
            if (double) {
              const anchor = pickGround(node, e.clientX, e.clientY)
              if (anchor) send({ _tag: "FlyIn", anchor })
              return
            }
            const box = node.getBoundingClientRect()
            send({ _tag: "Tap", id: stage.labels?.hit(e.clientX - box.left, e.clientY - box.top) ?? null })
            return
          }
          if (pointers.size === 0 && !turning && now - lastMove < 80) {
            const speed = Math.hypot(velocity[0], velocity[1])
            if (speed > 2) send({ _tag: "Fling", vx: velocity[0], vz: velocity[1] })
          }
          twoFinger = undefined
        }

        const wheel = (e: WheelEvent) => {
          e.preventDefault()
          const delta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
          const factor = Math.exp(delta * (e.ctrlKey ? 0.012 : 0.0016))
          send({ _tag: "Zoom", factor, anchor: pickGround(node, e.clientX, e.clientY) })
        }

        const tick = () => {
          raf = 0
          if (keys.size === 0) return
          const has = (...k: Array<string>) => k.some((x) => keys.has(x))
          const forward = (has("w", "arrowup") ? 1 : 0) - (has("s", "arrowdown") ? 1 : 0)
          const right = (has("d", "arrowright") ? 1 : 0) - (has("a", "arrowleft") ? 1 : 0)
          const upDown = (has("r", "+", "=") ? 1 : 0) - (has("f", "-") ? 1 : 0)
          const turn = (has("e") ? 1 : 0) - (has("q") ? 1 : 0)
          send({ _tag: "Fly", forward, right, up: upDown, turn })
          raf = requestAnimationFrame(tick)
        }
        const keydown = (e: KeyboardEvent) => {
          if (e.target instanceof HTMLInputElement || e.metaKey || e.ctrlKey) return
          const key = e.key.toLowerCase()
          if (!["w", "a", "s", "d", "q", "e", "r", "f", "+", "=", "-", "arrowup", "arrowdown", "arrowleft", "arrowright"].includes(key)) return
          e.preventDefault()
          keys.add(key)
          if (!raf) raf = requestAnimationFrame(tick)
        }
        const keyup = (e: KeyboardEvent) => keys.delete(e.key.toLowerCase())
        const blur = () => keys.clear()
        const menu = (e: Event) => e.preventDefault()

        node.addEventListener("pointerdown", down)
        node.addEventListener("pointermove", move)
        node.addEventListener("pointerup", up)
        node.addEventListener("pointercancel", up)
        node.addEventListener("wheel", wheel, { passive: false })
        node.addEventListener("contextmenu", menu)
        window.addEventListener("keydown", keydown)
        window.addEventListener("keyup", keyup)
        window.addEventListener("blur", blur)
        return () => {
          node.removeEventListener("pointerdown", down)
          node.removeEventListener("pointermove", move)
          node.removeEventListener("pointerup", up)
          node.removeEventListener("pointercancel", up)
          node.removeEventListener("wheel", wheel)
          node.removeEventListener("contextmenu", menu)
          window.removeEventListener("keydown", keydown)
          window.removeEventListener("keyup", keyup)
          window.removeEventListener("blur", blur)
          if (raf) cancelAnimationFrame(raf)
        }
      }),
      (release) => Effect.sync(release)
    )
  )
)
