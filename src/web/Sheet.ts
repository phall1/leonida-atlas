/**
 * The phone bottom sheet: three snap points (peek, half, full) moved by touch
 * with drag physics. The sheet follows the finger, rubber-bands past its
 * ends, and on release settles on the snap point its velocity carries it to.
 * Content scrolls only at full; pulling down from the top of the content at
 * full moves the sheet again. On desktop the element is a side panel and this
 * mount stays out of the way.
 *
 * The visible height is published as `--atlas-sheet-h` on the root element
 * and as an `atlas:sheet` window event, so the map can keep focused places
 * above the sheet.
 */
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { buzz, HAPTIC } from "./haptics.ts"
import { DESKTOP_MIN_WIDTH } from "./shell.ts"

export const Snap = Schema.Literals(["peek", "half", "full"])
export type Snap = typeof Snap.Type

const SNAPS: ReadonlyArray<Snap> = ["peek", "half", "full"]
/** Space left above the sheet at full, so the map is still there to grab. */
const TOP_GAP = 56
const HALF = 0.56
/** How far ahead a release is projected (ms of travel at the release velocity). */
const PROJECT_MS = 200

const isPhone = () => globalThis.innerWidth < DESKTOP_MIN_WIDTH
const reducedMotion = () => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true

export const AttachSheet = Mount.makeStream(
  "AttachSheet",
  { args: { snap: Snap } },
  (node: HTMLElement, initial, changes) =>
    Stream.callback<Snap>(Effect.fnUntraced(function*(queue) {
      let snap: Snap = initial.snap
      const scroller = () => node.querySelector<HTMLElement>("[data-sheet-scroll]")
      const peekBox = () => node.querySelector<HTMLElement>("[data-sheet-peek]")

      const sheetHeight = () => globalThis.innerHeight - TOP_GAP
      const safeBottom = () => Number.parseFloat(getComputedStyle(node).paddingBottom) || 0
      /** Visible height of the sheet at a snap point. */
      const visible = (s: Snap) => {
        const full = sheetHeight()
        if (s === "full") return full
        if (s === "half") return Math.min(full, Math.round(globalThis.innerHeight * HALF))
        const box = peekBox()
        return Math.min(full, Math.round((box ? box.offsetTop + box.offsetHeight : 132) + safeBottom()))
      }
      const offsetOf = (s: Snap) => sheetHeight() - visible(s)

      const publish = (height: number) => {
        document.documentElement.style.setProperty("--atlas-sheet-h", `${Math.round(height)}px`)
        globalThis.dispatchEvent(new CustomEvent("atlas:sheet", { detail: { height: Math.round(height) } }))
      }

      const place = (offset: number, animate: boolean) => {
        node.style.transition = animate && !reducedMotion() ? "transform 380ms cubic-bezier(.2,.9,.25,1)" : "none"
        node.style.transform = `translate3d(0,${offset}px,0)`
      }

      const settle = (s: Snap, animate: boolean) => {
        snap = s
        node.dataset.snap = s
        if (!isPhone()) {
          node.style.transform = ""
          node.style.transition = ""
          node.style.height = ""
          publish(0)
          return
        }
        node.style.height = `${sheetHeight()}px`
        place(offsetOf(s), animate)
        publish(visible(s))
      }

      // Drag state.
      let startY = 0
      let startX = 0
      let startOffset = 0
      let offset = 0
      let mode: "idle" | "pending" | "drag" | "scroll" = "idle"
      let fromContent = false
      let samples: Array<{ y: number; t: number }> = []
      let draggedAt = 0

      const rubber = (value: number) => {
        const min = 0
        const max = offsetOf("peek")
        if (value < min) return min - (min - value) * 0.3
        if (value > max) return max + (value - max) * 0.3
        return value
      }

      const onStart = (event: TouchEvent) => {
        if (!isPhone() || event.touches.length !== 1) return
        const touch = event.touches[0]!
        const target = event.target as Element | null
        fromContent = !!target?.closest("[data-sheet-scroll]")
        startY = touch.clientY
        startX = touch.clientX
        startOffset = offsetOf(snap)
        offset = startOffset
        mode = "pending"
        samples = [{ y: touch.clientY, t: event.timeStamp }]
      }

      const onMove = (event: TouchEvent) => {
        if (mode === "idle" || mode === "scroll") return
        const touch = event.touches[0]
        if (!touch) return
        const dy = touch.clientY - startY
        if (mode === "pending") {
          if (Math.abs(dy) < 6) return
          const content = scroller()
          const atTop = !content || content.scrollTop <= 0
          // At full the content scrolls; the sheet only moves when pulled down from the top.
          if (fromContent && snap === "full" && !(atTop && dy > 0)) {
            mode = "scroll"
            return
          }
          // A sideways swipe (the chips row) is not a sheet drag.
          if (Math.abs(touch.clientX - startX) > Math.abs(dy)) {
            mode = "scroll"
            return
          }
          mode = "drag"
          node.classList.add("dragging")
          ;(document.activeElement as HTMLElement | null)?.blur?.()
        }
        event.preventDefault()
        offset = rubber(startOffset + dy)
        place(offset, false)
        publish(sheetHeight() - offset)
        samples.push({ y: touch.clientY, t: event.timeStamp })
        if (samples.length > 6) samples.shift()
      }

      const onEnd = (event: TouchEvent) => {
        if (mode !== "drag") {
          mode = "idle"
          return
        }
        mode = "idle"
        node.classList.remove("dragging")
        draggedAt = event.timeStamp
        const last = samples[samples.length - 1]!
        const first = samples.find((s) => last.t - s.t <= 100) ?? samples[0]!
        const velocity = last.t > first.t ? (last.y - first.y) / (last.t - first.t) : 0
        const projected = offset + velocity * PROJECT_MS
        let next = SNAPS.reduce((best, s) => (Math.abs(offsetOf(s) - projected) < Math.abs(offsetOf(best) - projected) ? s : best), snap)
        // A clear flick always moves at least one step.
        if (next === snap && Math.abs(velocity) > 0.5) {
          const i = SNAPS.indexOf(snap) + (velocity < 0 ? 1 : -1)
          next = SNAPS[Math.max(0, Math.min(SNAPS.length - 1, i))]!
        }
        if (next !== "full") scroller()?.scrollTo({ top: 0 })
        if (next !== snap) buzz(HAPTIC.tick)
        settle(next, true)
        Queue.offerUnsafe(queue, next)
      }

      // A drag must not also click what the finger started on.
      const onClick = (event: MouseEvent) => {
        if (event.timeStamp - draggedAt < 350) {
          event.preventDefault()
          event.stopPropagation()
        }
      }

      const onResize = () => settle(snap, false)
      // The header changes height (chips come and go): keep the peek edge on it.
      let peekHeight = 0
      const peekObserver = new ResizeObserver(() => {
        const height = peekBox()?.offsetHeight ?? 0
        if (height === peekHeight) return
        peekHeight = height
        if (mode !== "drag") settle(snap, snap === "peek")
      })

      yield* Effect.acquireRelease(
        Effect.sync(() => {
          node.addEventListener("touchstart", onStart, { passive: true })
          node.addEventListener("touchmove", onMove, { passive: false })
          node.addEventListener("touchend", onEnd)
          node.addEventListener("touchcancel", onEnd)
          node.addEventListener("click", onClick, true)
          globalThis.addEventListener("resize", onResize)
          const box = peekBox()
          if (box) peekObserver.observe(box)
        }),
        () =>
          Effect.sync(() => {
            node.removeEventListener("touchstart", onStart)
            node.removeEventListener("touchmove", onMove)
            node.removeEventListener("touchend", onEnd)
            node.removeEventListener("touchcancel", onEnd)
            node.removeEventListener("click", onClick, true)
            globalThis.removeEventListener("resize", onResize)
            peekObserver.disconnect()
          })
      )

      // The peek height depends on the header's layout; wait a frame for it.
      settle(snap, false)
      requestAnimationFrame(() => settle(snap, false))

      yield* Stream.runForEach(changes, (args) =>
        Effect.sync(() => {
          if (mode === "drag" || args.snap === snap) return
          if (args.snap !== "full") scroller()?.scrollTo({ top: 0 })
          settle(args.snap, true)
        })).pipe(Effect.forkScoped)
    }))
)
