/**
 * Swipe a card sideways to dismiss it. The card follows the finger
 * horizontally; let go past a third of its width, or flick, and it slides
 * out and the mount reports it. A vertical gesture is left to the sheet
 * (Sheet.ts treats a sideways start as "not a sheet drag"), and so is a
 * horizontal one that starts on something that scrolls sideways (chips).
 */
import { Effect, Queue, Stream } from "effect"
import { Mount } from "effect/ui"
import { buzz, HAPTIC } from "./haptics.ts"

const reducedMotion = () => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true

export const AttachSwipe = Mount.makeStream(
  "AttachSwipe",
  { args: {} },
  (node: HTMLElement) =>
    Stream.callback<void>(Effect.fnUntraced(function*(queue) {
      let x0 = 0
      let y0 = 0
      let dx = 0
      let mode: "idle" | "pending" | "swipe" | "other" = "idle"
      let samples: Array<{ x: number; t: number }> = []

      const reset = (animate: boolean) => {
        node.style.transition = animate && !reducedMotion() ? "transform 220ms cubic-bezier(.2,.9,.25,1), opacity 220ms ease" : "none"
        node.style.transform = ""
        node.style.opacity = ""
      }

      const onStart = (event: TouchEvent) => {
        const touch = event.touches[0]
        if (event.touches.length !== 1 || !touch) return
        const target = event.target as Element | null
        if (target?.closest(".chip-row, .shelf, input")) return
        x0 = touch.clientX
        y0 = touch.clientY
        dx = 0
        mode = "pending"
        samples = [{ x: touch.clientX, t: event.timeStamp }]
      }
      const onMove = (event: TouchEvent) => {
        const touch = event.touches[0]
        if (!touch || mode === "idle" || mode === "other") return
        const mx = touch.clientX - x0
        const my = touch.clientY - y0
        if (mode === "pending") {
          if (Math.hypot(mx, my) < 10) return
          mode = Math.abs(mx) > Math.abs(my) * 1.4 ? "swipe" : "other"
          if (mode === "other") return
        }
        event.preventDefault()
        dx = mx
        node.style.transition = "none"
        node.style.transform = `translate3d(${dx}px,0,0)`
        node.style.opacity = String(Math.max(0.35, 1 - Math.abs(dx) / (node.offsetWidth || 360)))
        samples.push({ x: touch.clientX, t: event.timeStamp })
        if (samples.length > 6) samples.shift()
      }
      const onEnd = () => {
        if (mode !== "swipe") {
          mode = "idle"
          return
        }
        mode = "idle"
        const first = samples[0]!
        const last = samples[samples.length - 1]!
        const velocity = last.t > first.t ? (last.x - first.x) / (last.t - first.t) : 0
        const width = node.offsetWidth || 360
        if (Math.abs(dx) > width / 3 || (Math.abs(velocity) > 0.6 && Math.sign(velocity) === Math.sign(dx))) {
          const out = Math.sign(dx || velocity) * width
          node.style.transition = reducedMotion() ? "none" : "transform 180ms ease-in, opacity 180ms ease-in"
          node.style.transform = `translate3d(${out}px,0,0)`
          node.style.opacity = "0"
          buzz(HAPTIC.tick)
          setTimeout(() => {
            Queue.offerUnsafe(queue, undefined)
            // If the view reuses this element for the next card, it must come back in place.
            requestAnimationFrame(() => requestAnimationFrame(() => reset(false)))
          }, reducedMotion() ? 0 : 170)
        } else {
          reset(true)
        }
      }

      yield* Effect.acquireRelease(
        Effect.sync(() => {
          node.addEventListener("touchstart", onStart, { passive: true })
          node.addEventListener("touchmove", onMove, { passive: false })
          node.addEventListener("touchend", onEnd)
          node.addEventListener("touchcancel", onEnd)
        }),
        () =>
          Effect.sync(() => {
            node.removeEventListener("touchstart", onStart)
            node.removeEventListener("touchmove", onMove)
            node.removeEventListener("touchend", onEnd)
            node.removeEventListener("touchcancel", onEnd)
          })
      )
    }))
)
