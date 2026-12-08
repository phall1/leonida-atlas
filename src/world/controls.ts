/**
 * Map gestures as an Effect UI mount. Orbit (the default): one finger drags
 * the ground, two pinch, twist and tilt, a double tap flies in, a tap opens a
 * place; the mouse wheel zooms at the cursor, a right drag turns and tilts,
 * and the keyboard flies (WASD or arrows, Q/E turn, R/F or +/- zoom, Shift
 * faster). Drone (`stage.drone`): a click captures the mouse to look around,
 * WASD flies along the view, Space/E up, C/Q down, Shift boosts; on touch,
 * one finger looks, a stick flies and two fingers climb.
 *
 * Each gesture is measured against the rendered camera and the ground, and
 * reported as an intent for the Model's pure camera functions (camera.ts).
 * Held keys ease in and out (`approach`), so the camera accelerates smoothly.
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
  | { readonly _tag: "TapBuilding"; readonly name: string; readonly height: number; readonly kind: number; readonly at: readonly [number, number, number] }
  | { readonly _tag: "Fly"; readonly forward: number; readonly right: number; readonly up: number; readonly turn: number; readonly dt: number }
  | { readonly _tag: "Look"; readonly heading: number; readonly pitch: number }
  | { readonly _tag: "Drone"; readonly forward: number; readonly right: number; readonly up: number; readonly boost: boolean; readonly dt: number }
  | { readonly _tag: "Locked"; readonly locked: boolean }

type Axis = "forward" | "right" | "up" | "turn"
export type Axes = Record<Axis, number>
const AXES: ReadonlyArray<Axis> = ["forward", "right", "up", "turn"]

/** Which key (by `KeyboardEvent.code`, so WASD is where it is on any layout) drives which axis, and which way. */
const ORBIT_KEYS: Record<string, readonly [Axis, number]> = {
  KeyW: ["forward", 1], ArrowUp: ["forward", 1], KeyS: ["forward", -1], ArrowDown: ["forward", -1],
  KeyD: ["right", 1], ArrowRight: ["right", 1], KeyA: ["right", -1], ArrowLeft: ["right", -1],
  KeyR: ["up", 1], Equal: ["up", 1], NumpadAdd: ["up", 1], KeyF: ["up", -1], Minus: ["up", -1], NumpadSubtract: ["up", -1],
  KeyE: ["turn", 1], KeyQ: ["turn", -1]
}
const DRONE_KEYS: Record<string, readonly [Axis, number]> = {
  KeyW: ["forward", 1], ArrowUp: ["forward", 1], KeyS: ["forward", -1], ArrowDown: ["forward", -1],
  KeyD: ["right", 1], ArrowRight: ["right", 1], KeyA: ["right", -1], ArrowLeft: ["right", -1],
  Space: ["up", 1], KeyE: ["up", 1], KeyR: ["up", 1], KeyC: ["up", -1], KeyQ: ["up", -1], KeyF: ["up", -1]
}
/** Orbit keys go this much faster with Shift; the drone boosts (camera.ts `droneMove`). */
const ORBIT_BOOST = 3
/** How fast held keys ease in and out, per second. */
const RATE = { in: 7, out: 9 } as const
/** Mouse look while captured, in radians per pixel. */
const LOOK = 0.0022

/** Eases `current` toward `target` over `dt` seconds at `rate` per second: frame-rate independent. */
export const approach = (current: number, target: number, dt: number, rate: number) => target + (current - target) * Math.exp(-rate * dt)

/**
 * Eases each axis of `speed` toward `want` × `boost` over `dt` seconds, in
 * place; an axis let go settles to exactly 0. Whether anything still moves.
 */
export const easeAxes = (speed: Axes, want: Axes, boost: number, dt: number) => {
  let moving = false
  for (const axis of AXES) {
    const target = want[axis] * boost
    speed[axis] = approach(speed[axis], target, dt, target === 0 ? RATE.out : RATE.in)
    if (target === 0 && Math.abs(speed[axis]) < 0.003) speed[axis] = 0
    if (speed[axis] !== 0) moving = true
  }
  return moving
}

const unit = (v: number) => Math.max(-1, Math.min(1, v))

/** Adds the touch stick (screen down is back) to the drone's axes, in place. */
const withStick = (want: Axes, stick: { readonly x: number; readonly y: number }) => {
  want.forward = unit(want.forward - stick.y)
  want.right = unit(want.right + stick.x)
}

/** The axes held keys ask for. */
export const keyAxes = (held: ReadonlySet<string>, drone: boolean): Axes => {
  const map = drone ? DRONE_KEYS : ORBIT_KEYS
  const axes: Axes = { forward: 0, right: 0, up: 0, turn: 0 }
  for (const code of held) {
    const entry = map[code]
    if (entry) axes[entry[0]] = unit(axes[entry[0]] + entry[1])
  }
  return axes
}

const raycaster = new Raycaster()
const ndc = new Vector2()
const plane = new Plane(new Vector3(0, 1, 0), 0)
const hit = new Vector3()

/** The building under client point (x, y), if one is drawn there. */
const buildingUnder = (node: HTMLElement, x: number, y: number) => {
  const camera = stage.camera
  if (!camera || !stage.world) return undefined
  const box = node.getBoundingClientRect()
  ndc.set(((x - box.left) / box.width) * 2 - 1, -((y - box.top) / box.height) * 2 + 1)
  raycaster.setFromCamera(ndc, camera)
  return stage.world.pickBuilding(raycaster)
}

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

/** An angle difference the short way round, within ±π. */
const shortTurn = (a: number) => {
  if (a > Math.PI) return a - 2 * Math.PI
  return a < -Math.PI ? a + 2 * Math.PI : a
}

/** Keys a text field, a slider or a button keeps for itself. */
const ownsKeys = (target: EventTarget | null, code: string) => {
  if (!(target instanceof HTMLElement)) return false
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement || target.isContentEditable) return true
  // Space and Enter press a focused button.
  return (code === "Space" || code === "Enter") && target instanceof HTMLButtonElement
}

type Pointer = { x: number; y: number; startX: number; startY: number; at: number; type: string }

/** The on-screen stick for flying the drone by touch: its offset from centre, -1 to 1 on each axis. */
const makeStick = (node: HTMLElement) => {
  const base = document.createElement("div")
  base.className = "stick"
  base.setAttribute("aria-hidden", "true")
  const knob = document.createElement("i")
  base.appendChild(knob)
  node.appendChild(base)
  const state = { x: 0, y: 0, id: -1 }
  const RADIUS = 44
  const set = (e: PointerEvent) => {
    const box = base.getBoundingClientRect()
    let dx = e.clientX - (box.left + box.width / 2)
    let dy = e.clientY - (box.top + box.height / 2)
    const length = Math.hypot(dx, dy)
    if (length > RADIUS) {
      dx = (dx / length) * RADIUS
      dy = (dy / length) * RADIUS
    }
    state.x = dx / RADIUS
    state.y = dy / RADIUS
    knob.style.transform = `translate(${dx.toFixed(1)}px, ${dy.toFixed(1)}px)`
  }
  const release = () => {
    state.id = -1
    state.x = 0
    state.y = 0
    knob.style.transform = ""
  }
  return { base, state, set, release }
}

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
        const held = new Set<string>()
        let shift = false
        let raf = 0
        let lastFrame = 0
        const speed: Axes = { forward: 0, right: 0, up: 0, turn: 0 }
        const stick = makeStick(node)
        const locked = () => document.pointerLockElement === node

        const two = () => {
          const [a, b] = [...pointers.values()] as [Pointer, Pointer]
          return {
            dist: Math.hypot(a.x - b.x, a.y - b.y),
            angle: Math.atan2(b.y - a.y, b.x - a.x),
            cx: (a.x + b.x) / 2,
            cy: (a.y + b.y) / 2
          }
        }

        /* ---------------------------------------------------- keys and stick: one eased loop */

        const tick = (now: number) => {
          raf = 0
          const dt = Math.min(0.1, Math.max(0.001, (now - lastFrame) / 1000))
          lastFrame = now
          const drone = stage.drone
          const want = keyAxes(held, drone)
          if (drone && stick.state.id >= 0) withStick(want, stick.state)
          if (!easeAxes(speed, want, !drone && shift ? ORBIT_BOOST : 1, dt)) return
          if (drone) send({ _tag: "Drone", forward: speed.forward, right: speed.right, up: speed.up, boost: shift, dt })
          else send({ _tag: "Fly", forward: speed.forward, right: speed.right, up: speed.up, turn: speed.turn, dt })
          raf = requestAnimationFrame(tick)
        }
        const run = () => {
          if (raf) return
          lastFrame = performance.now()
          raf = requestAnimationFrame(tick)
        }

        const keydown = (e: KeyboardEvent) => {
          shift = e.shiftKey
          if (e.metaKey || e.ctrlKey || e.altKey || ownsKeys(e.target, e.code)) return
          const map = stage.drone ? DRONE_KEYS : ORBIT_KEYS
          if (!(e.code in map)) return
          e.preventDefault()
          held.add(e.code)
          run()
        }
        const keyup = (e: KeyboardEvent) => {
          shift = e.shiftKey
          held.delete(e.code)
        }
        const blur = () => {
          held.clear()
          shift = false
        }

        /* ---------------------------------------------------- pointers */

        const stickDown = (e: PointerEvent) => {
          e.stopPropagation()
          stick.base.setPointerCapture(e.pointerId)
          stick.state.id = e.pointerId
          stick.set(e)
          run()
        }
        const stickMove = (e: PointerEvent) => {
          e.stopPropagation()
          if (e.pointerId === stick.state.id) stick.set(e)
        }
        const stickUp = (e: PointerEvent) => {
          e.stopPropagation()
          if (e.pointerId === stick.state.id) stick.release()
        }

        const down = (e: PointerEvent) => {
          node.setPointerCapture(e.pointerId)
          pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, startX: e.clientX, startY: e.clientY, at: e.timeStamp, type: e.pointerType })
          velocity = [0, 0]
          turning = !stage.drone && (e.button === 2 || e.ctrlKey || e.shiftKey || e.altKey)
          if (!stage.drone) anchorHeight = pickGround(node, e.clientX, e.clientY)?.[1] ?? 0
          twoFinger = pointers.size === 2 ? two() : undefined
        }

        /** Drone: a drag looks (the world follows the finger, as in Street View); two fingers up or down climb. */
        const droneMove = (e: PointerEvent, px: number, py: number) => {
          if (locked()) return
          if (pointers.size === 1) {
            const k = Math.PI / Math.max(320, node.clientWidth)
            send({ _tag: "Look", heading: (e.clientX - px) * k, pitch: (e.clientY - py) * k })
            return
          }
          if (pointers.size === 2 && twoFinger) {
            const next = two()
            const dy = next.cy - twoFinger.cy
            if (Math.abs(dy) > 0.5) send({ _tag: "Drone", forward: 0, right: 0, up: (-dy / Math.max(1, node.clientHeight)) * 3, boost: false, dt: 1 })
            twoFinger = next
          }
        }

        const orbitMove = (e: PointerEvent, px: number, py: number) => {
          if (pointers.size === 1) {
            if (turning) {
              send({ _tag: "Turn", heading: -((e.clientX - px) / node.clientWidth) * Math.PI * 1.2, pitch: ((e.clientY - py) / node.clientHeight) * 1.6 })
              return
            }
            const from = groundPoint(node, px, py, anchorHeight)
            const to = groundPoint(node, e.clientX, e.clientY, anchorHeight)
            if (!from || !to) return
            send({ _tag: "Pan", from: [from[0], from[2]], to: [to[0], to[2]] })
            const now = e.timeStamp
            const dt = Math.max(1, now - lastMove) / 1000
            lastMove = now
            const k = 0.35
            velocity = [velocity[0] * (1 - k) + ((from[0] - to[0]) / dt) * k, velocity[1] * (1 - k) + ((from[2] - to[2]) / dt) * k]
            return
          }
          if (pointers.size === 2 && twoFinger) orbitTwo()
        }

        const orbitTwo = () => {
          if (!twoFinger) return
          const next = two()
          const factor = twoFinger.dist / Math.max(1, next.dist)
          const anchor = pickGround(node, next.cx, next.cy)
          if (Math.abs(1 - factor) > 0.002) send({ _tag: "Zoom", factor, anchor })
          const dAngle = shortTurn(next.angle - twoFinger.angle)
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

        const move = (e: PointerEvent) => {
          const p = pointers.get(e.pointerId)
          if (!p) return
          const px = p.x
          const py = p.y
          p.x = e.clientX
          p.y = e.clientY
          if (stage.drone) droneMove(e, px, py)
          else orbitMove(e, px, py)
        }

        const labelAt = (x: number, y: number) => {
          const box = node.getBoundingClientRect()
          return stage.labels?.hit(x - box.left, y - box.top) ?? null
        }

        /** A tap: a label opens its place; in orbit a double tap flies in and empty ground closes the card; in drone a click captures the mouse. */
        const tapped = (e: PointerEvent, p: Pointer, now: number) => {
          const id = labelAt(e.clientX, e.clientY)
          if (stage.drone) {
            if (id) send({ _tag: "Tap", id })
            else if (p.type === "mouse" && !locked()) void Promise.resolve(node.requestPointerLock?.()).catch(() => undefined)
            return
          }
          const double = now - lastTap < 320 && Math.hypot(e.clientX - lastTapX, e.clientY - lastTapY) < 30
          lastTap = double ? 0 : now
          lastTapX = e.clientX
          lastTapY = e.clientY
          if (double) {
            const anchor = pickGround(node, e.clientX, e.clientY)
            if (anchor) send({ _tag: "FlyIn", anchor })
            return
          }
          const building = id ? undefined : buildingUnder(node, e.clientX, e.clientY)
          if (building) {
            const { name, height, kind } = building.building
            send({ _tag: "TapBuilding", name, height, kind, at: [building.point.x, building.point.y, building.point.z] })
            return
          }
          send({ _tag: "Tap", id })
        }

        const up = (e: PointerEvent) => {
          const p = pointers.get(e.pointerId)
          pointers.delete(e.pointerId)
          if (!p) return
          const now = e.timeStamp
          // A tap: the pointer hardly moved (a finger also lifted soon). Event times, so a busy frame never turns a click into a drag.
          const still = Math.hypot(p.x - p.startX, p.y - p.startY) < 8 && (p.type === "mouse" || now - p.at < 500)
          if (pointers.size === 1) {
            // Lifting one of two fingers: carry on dragging with the other from where it is.
            twoFinger = undefined
            return
          }
          if (still && pointers.size === 0 && !turning) {
            tapped(e, p, now)
            return
          }
          if (pointers.size === 0) flingOut(now)
          twoFinger = undefined
        }

        /** A drag let go while still moving carries on (orbit only). */
        const flingOut = (now: number) => {
          if (stage.drone || turning || now - lastMove >= 80) return
          if (Math.hypot(velocity[0], velocity[1]) > 2) send({ _tag: "Fling", vx: velocity[0], vz: velocity[1] })
        }

        const wheel = (e: WheelEvent) => {
          e.preventDefault()
          const delta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY
          if (stage.drone) {
            // The wheel nudges the drone forward and back along the view.
            send({ _tag: "Drone", forward: Math.max(-1, Math.min(1, -delta / 100)), right: 0, up: 0, boost: e.shiftKey, dt: 0.12 })
            return
          }
          // A trackpad pinch arrives as a wheel with ctrlKey and small deltas: zoom faster per unit so it tracks the fingers.
          const factor = Math.exp(delta * (e.ctrlKey ? 0.012 : 0.0016))
          send({ _tag: "Zoom", factor, anchor: pickGround(node, e.clientX, e.clientY) })
        }

        /** Captured mouse: every movement looks (mouse-look: right turns right, up looks up). */
        const mouseLook = (e: MouseEvent) => {
          if (!locked() || !stage.drone) return
          send({ _tag: "Look", heading: -e.movementX * LOOK, pitch: -e.movementY * LOOK })
        }
        const lockChange = () => {
          held.clear()
          send({ _tag: "Locked", locked: locked() })
        }
        const menu = (e: Event) => e.preventDefault()

        stick.base.addEventListener("pointerdown", stickDown)
        stick.base.addEventListener("pointermove", stickMove)
        stick.base.addEventListener("pointerup", stickUp)
        stick.base.addEventListener("pointercancel", stickUp)
        node.addEventListener("pointerdown", down)
        node.addEventListener("pointermove", move)
        node.addEventListener("pointerup", up)
        node.addEventListener("pointercancel", up)
        node.addEventListener("wheel", wheel, { passive: false })
        node.addEventListener("contextmenu", menu)
        document.addEventListener("mousemove", mouseLook)
        document.addEventListener("pointerlockchange", lockChange)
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
          document.removeEventListener("mousemove", mouseLook)
          document.removeEventListener("pointerlockchange", lockChange)
          window.removeEventListener("keydown", keydown)
          window.removeEventListener("keyup", keyup)
          window.removeEventListener("blur", blur)
          stick.base.remove()
          if (raf) cancelAnimationFrame(raf)
        }
      }),
      (release) => Effect.sync(release)
    )
  )
)
