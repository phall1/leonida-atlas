/**
 * Sideways swipes, with velocity and springs:
 *
 * - `AttachSwipe`: swipe a card sideways to dismiss it. The card follows the
 *   finger; let go past a third of its width, or flick, and it carries on
 *   out at the speed it was thrown; otherwise it springs back. A touch
 *   catches it mid-spring.
 * - `AttachEdgeSwipe`: from the left edge, drag the content right to go
 *   back a step, the way iOS goes back.
 *
 * A vertical gesture is left to the sheet (Sheet.ts treats a sideways start
 * as "not a sheet drag"), and so is a horizontal one that starts on
 * something that scrolls sideways (chips, shelves).
 */
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { type Spring, SPRING_SNAPPY, springAt, VelocityTracker } from "./engine/physics.ts"
import { buzz, HAPTIC } from "./haptics.ts"
import { DESKTOP_MIN_WIDTH } from "./shell.ts"

const reducedMotion = () => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true
/** Touches this close to the left edge start an edge swipe. */
const EDGE = 24

type Drag = {
  /** Whether a touch starting here (client x, target) may become this swipe. */
  readonly accepts: (x: number, target: Element | null) => boolean
  /** Draws the swipe at `dx` (px, signed). */
  readonly draw: (dx: number) => void
  /** Swipes that go only one way (right, for back). */
  readonly rightOnly?: boolean
  readonly done: () => void
}

/**
 * The horizontal drag shared by both swipes: decides the axis, follows the
 * finger, and on release either throws the element out at its speed or
 * springs it home with that speed. Returns the listeners to attach.
 */
const horizontalDrag = (node: HTMLElement, d: Drag) => {
  let x0 = 0
  let y0 = 0
  let dx = 0
  let base = 0
  let mode: "idle" | "pending" | "swipe" | "other" = "idle"
  const tracker = new VelocityTracker(100)
  let frame = 0
  let anim: { from: number; to: number; v: number; start: number; spring: Spring | null; out: boolean } | null = null

  const step = (t: number) => {
    frame = 0
    if (!anim) return
    const a = anim
    const elapsed = Math.max(0, t - a.start)
    if (a.spring) {
      const [x, v] = springAt(a.spring, a.from - a.to, a.v, elapsed)
      if (Math.abs(x) < 0.3 && Math.abs(v) < 0.02) {
        dx = a.to
        anim = null
      } else dx = a.to + x
    } else {
      // Thrown out: constant speed, at least fast enough to be gone in 220 ms.
      const speed = Math.max(Math.abs(a.v), Math.abs(a.to - a.from) / 220)
      dx = a.from + Math.sign(a.to - a.from) * Math.min(Math.abs(a.to - a.from), speed * elapsed)
      if (dx === a.to) anim = null
    }
    d.draw(dx)
    if (anim) frame = requestAnimationFrame(step)
    else if (a.out) {
      d.done()
      // If the view reuses this element for the next card, it must come back in place.
      requestAnimationFrame(() => requestAnimationFrame(() => d.draw((dx = 0))))
    }
  }
  const animate = (to: number, v: number, spring: Spring | null, out: boolean) => {
    if (reducedMotion()) {
      dx = to
      d.draw(dx)
      if (out) {
        d.done()
        d.draw((dx = 0))
      }
      return
    }
    anim = { from: dx, to, v, start: performance.now(), spring, out }
    if (!frame) frame = requestAnimationFrame(step)
  }

  const onStart = (event: TouchEvent) => {
    const touch = event.touches[0]
    if (event.touches.length !== 1 || !touch) return
    if (!d.accepts(touch.clientX, event.target as Element | null)) return
    // Caught mid-flight: carry on from where it is (a card on its way out is let go).
    if (anim && !anim.out) {
      anim = null
      if (frame) cancelAnimationFrame(frame)
      frame = 0
    } else if (anim) return
    x0 = touch.clientX
    y0 = touch.clientY
    base = dx
    mode = "pending"
    tracker.reset()
    tracker.add(event.timeStamp, touch.clientX)
  }
  const onMove = (event: TouchEvent) => {
    const touch = event.touches[0]
    if (!touch || mode === "idle" || mode === "other") return
    const mx = touch.clientX - x0
    const my = touch.clientY - y0
    if (mode === "pending") {
      if (Math.hypot(mx, my) < 10 && base === 0) return
      mode = Math.abs(mx) > Math.abs(my) * 1.4 || base !== 0 ? "swipe" : "other"
      if (mode === "other") return
    }
    event.preventDefault()
    dx = base + mx
    // Against its way, a one-way swipe barely gives.
    if (d.rightOnly && dx < 0) dx = dx * 0.15
    d.draw(dx)
    tracker.add(event.timeStamp, touch.clientX)
  }
  const onEnd = (event: TouchEvent) => {
    if (mode !== "swipe") {
      mode = "idle"
      return
    }
    mode = "idle"
    const velocity = tracker.velocity(event.timeStamp)
    const width = node.offsetWidth || 360
    const flung = Math.abs(velocity) > 0.5 && Math.sign(velocity) === Math.sign(dx)
    const far = Math.abs(dx) > width / 3 && Math.sign(velocity) !== -Math.sign(dx)
    if ((flung || far) && (!d.rightOnly || dx > 0)) {
      buzz(HAPTIC.tick)
      animate(Math.sign(dx || velocity) * width, velocity, null, true)
    } else animate(0, velocity, SPRING_SNAPPY, false)
  }
  return {
    attach: () => {
      node.addEventListener("touchstart", onStart, { passive: true })
      node.addEventListener("touchmove", onMove, { passive: false })
      node.addEventListener("touchend", onEnd)
      node.addEventListener("touchcancel", onEnd)
    },
    detach: () => {
      if (frame) cancelAnimationFrame(frame)
      node.removeEventListener("touchstart", onStart)
      node.removeEventListener("touchmove", onMove)
      node.removeEventListener("touchend", onEnd)
      node.removeEventListener("touchcancel", onEnd)
    }
  }
}

/** What moves sideways itself (text selection in the search), so a swipe there is not a gesture. */
const SIDEWAYS = "input"

export const AttachSwipe = Mount.makeStream(
  "AttachSwipe",
  { args: {} },
  (node: HTMLElement) =>
    Stream.callback<void>(Effect.fnUntraced(function*(queue) {
      const drag = horizontalDrag(node, {
        accepts: (_x, target) => !target?.closest(SIDEWAYS),
        draw: (dx) => {
          node.style.transform = dx ? `translate3d(${dx}px,0,0)` : ""
          node.style.opacity = dx ? String(Math.max(0.3, 1 - Math.abs(dx) / (node.offsetWidth || 360))) : ""
        },
        done: () => Queue.offerUnsafe(queue, undefined)
      })
      yield* Effect.acquireRelease(Effect.sync(drag.attach), () => Effect.sync(drag.detach))
    }))
)

/**
 * Back from the left edge: the content slides right under the finger, with a
 * shadow on its edge; past a third (or flicked), the mount reports it.
 * Touches on a card are the card's own swipe.
 */
export const AttachEdgeSwipe = Mount.makeStream(
  "AttachEdgeSwipe",
  { args: { enabled: Schema.Boolean } },
  (node: HTMLElement, initial, changes) =>
    Stream.callback<void>(Effect.fnUntraced(function*(queue) {
      let enabled = initial.enabled
      const drag = horizontalDrag(node, {
        accepts: (x, target) => enabled && x <= EDGE && !target?.closest(`.card, ${SIDEWAYS}`) && globalThis.innerWidth < DESKTOP_MIN_WIDTH,
        rightOnly: true,
        draw: (dx) => {
          node.style.transform = dx ? `translate3d(${dx}px,0,0)` : ""
          // The theme's shadow colour, deepening with the drag.
          node.style.boxShadow = dx > 0 ? `-12px 0 24px -12px rgb(from var(--shadow) r g b / ${Math.min(0.6, dx / 200)})` : ""
          node.style.opacity = dx > 0 ? String(1 - Math.min(0.5, dx / (node.offsetWidth || 360))) : ""
        },
        done: () => Queue.offerUnsafe(queue, undefined)
      })
      yield* Effect.acquireRelease(Effect.sync(drag.attach), () => Effect.sync(drag.detach))
      yield* Stream.runForEach(changes, (args) => Effect.sync(() => (enabled = args.enabled))).pipe(Effect.forkScoped)
    }))
)
