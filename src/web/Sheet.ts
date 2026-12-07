/**
 * The phone bottom sheet, with the physics of Apple Maps' card: three
 * detents (peek, half, full), one drag for the sheet and its list. Dragging
 * up moves the sheet until it is full, then scrolls the list in the same
 * gesture; dragging down scrolls the list back to its top, then brings the
 * sheet down. Past its ends the sheet rubber-bands. On release it settles,
 * on a spring, at the detent nearest to where its speed would carry it
 * (UIKit's projection); a list let go mid-scroll coasts like UIScrollView.
 * A touch catches the sheet or the list mid-flight. On desktop the element
 * is a side panel and this mount stays out of the way.
 *
 * The visible height is published, when the sheet comes to rest, as
 * `--atlas-sheet-h` on the root element and as an `atlas:sheet` window
 * event, so the map can keep focused places above the sheet.
 */
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { decayOffset, decayVelocity, nearestDetent, rubberBandInverse, rubberClamp, type Spring, springAt, VelocityTracker } from "./engine/physics.ts"
import { buzz, HAPTIC } from "./haptics.ts"
import { DESKTOP_MIN_WIDTH } from "./shell.ts"

export const Snap = Schema.Literals(["peek", "half", "full"])
export type Snap = typeof Snap.Type

const SNAPS: ReadonlyArray<Snap> = ["peek", "half", "full"]
/** Space left above the sheet at full, so the map is still there to grab. */
const TOP_GAP = 56
const HALF = 0.56
/** The settle: a natural response, barely overshooting. */
const SETTLE: Spring = { response: 440, damping: 0.88 }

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

      // Measured on resize and when the header changes, never while a finger moves.
      let height = globalThis.innerHeight
      let peekVisible = 132
      const measure = () => {
        height = globalThis.innerHeight
        const box = peekBox()
        const safe = Number.parseFloat(getComputedStyle(node).paddingBottom) || 0
        peekVisible = Math.round((box ? box.offsetTop + box.offsetHeight : 132) + safe)
      }
      const sheetHeight = () => height - TOP_GAP
      /** Visible height of the sheet at a snap point. */
      const visible = (s: Snap) => {
        const full = sheetHeight()
        if (s === "full") return full
        if (s === "half") return Math.min(full, Math.round(height * HALF))
        return Math.min(full, peekVisible)
      }
      const offsetOf = (s: Snap) => sheetHeight() - visible(s)
      const snapAt = (offset: number) => SNAPS.reduce((best, s) => (Math.abs(offsetOf(s) - offset) < Math.abs(offsetOf(best) - offset) ? s : best), snap)

      const publish = (h: number) => {
        document.documentElement.style.setProperty("--atlas-sheet-h", `${Math.round(h)}px`)
        globalThis.dispatchEvent(new CustomEvent("atlas:sheet", { detail: { height: Math.round(h) } }))
      }

      /** Where the sheet is drawn (px down from full). */
      let offset = 0
      const place = (y: number) => {
        offset = y
        node.style.transform = `translate3d(0,${y}px,0)`
      }

      // ------------------------------------------------------------ motion (one rAF loop for the spring and the list's coast)
      let frame = 0
      let spring: { from: number; to: number; v: number; start: number } | null = null
      let coast: { v: number; last: number } | null = null
      const stop = () => {
        spring = null
        coast = null
        if (frame) cancelAnimationFrame(frame)
        frame = 0
      }
      const tick = (t: number) => {
        frame = 0
        let more = false
        if (spring) {
          const [x, v] = springAt(SETTLE, spring.from - spring.to, spring.v, Math.max(0, t - spring.start))
          if (Math.abs(x) < 0.4 && Math.abs(v) < 0.02) {
            place(spring.to)
            spring = null
            publish(sheetHeight() - offset)
          } else {
            place(spring.to + x)
            more = true
          }
        }
        if (coast) {
          const content = scroller()
          const dt = Math.min(48, t - coast.last)
          coast.last = t
          if (!content) coast = null
          else {
            const max = content.scrollHeight - content.clientHeight
            const next = content.scrollTop + decayOffset(coast.v, dt)
            coast.v = decayVelocity(coast.v, dt)
            content.scrollTop = Math.max(0, Math.min(max, next))
            if (next <= 0 || next >= max || Math.abs(coast.v) < 0.02) coast = null
            else more = true
          }
        }
        if (more) frame = requestAnimationFrame(tick)
      }
      const run = () => {
        if (!frame) frame = requestAnimationFrame(tick)
      }

      const settle = (s: Snap, animate: boolean, velocity = 0) => {
        snap = s
        node.dataset.snap = s
        if (!isPhone()) {
          stop()
          node.style.transform = ""
          node.style.height = ""
          publish(0)
          return
        }
        node.style.height = `${sheetHeight()}px`
        const to = offsetOf(s)
        if (!animate || reducedMotion() || Math.abs(to - offset) < 0.5) {
          spring = null
          place(to)
          publish(visible(s))
          return
        }
        spring = { from: offset, to, v: velocity, start: performance.now() }
        // Where it is headed, for the map's padding, already.
        publish(visible(s))
        run()
      }

      // ------------------------------------------------------------ the drag
      let mode: "idle" | "pending" | "drag" | "aside" = "idle"
      let startX = 0
      let startY = 0
      let lastY = 0
      /** The sheet's offset as the finger asks for it, before the rubber band. */
      let raw = 0
      let fromContent = false
      let sheetMoved = false
      let draggedAt = 0
      const tracker = new VelocityTracker(100)
      const range = () => ({ min: 0, max: offsetOf("peek") })

      const onStart = (event: TouchEvent) => {
        if (!isPhone() || event.touches.length !== 1) return
        const touch = event.touches[0]!
        const target = event.target as Element | null
        fromContent = !!target?.closest("[data-sheet-scroll]")
        // Caught mid-flight: the sheet stays where the finger found it.
        stop()
        const { min, max } = range()
        raw = offset < min ? min + rubberBandInverse(offset - min, sheetHeight()) : offset > max ? max + rubberBandInverse(offset - max, sheetHeight()) : offset
        startX = touch.clientX
        startY = lastY = touch.clientY
        sheetMoved = false
        mode = "pending"
        tracker.reset()
        tracker.add(event.timeStamp, touch.clientY)
      }

      /** Spends a finger move on the sheet and the list in Apple Maps' order. */
      const consume = (dy: number) => {
        const content = fromContent ? scroller() : null
        const { min, max } = range()
        if (dy < 0) {
          // Up: the sheet rises to full first, then the list scrolls.
          const room = Math.max(0, raw - min)
          const toSheet = content ? Math.max(dy, -room) : dy
          raw += toSheet
          const rest = dy - toSheet
          if (rest < 0 && content) {
            const maxScroll = content.scrollHeight - content.clientHeight
            const before = content.scrollTop
            content.scrollTop = Math.min(maxScroll, before - rest)
            // Nothing left to scroll: the sheet stretches past full instead.
            raw += rest + (content.scrollTop - before)
          }
          if (toSheet) sheetMoved = true
        } else if (dy > 0) {
          // Down: the list returns to its top first, then the sheet comes down.
          let rest = dy
          if (content && content.scrollTop > 0 && raw <= min + 0.5) {
            const before = content.scrollTop
            content.scrollTop = Math.max(0, before - dy)
            rest = dy - (before - content.scrollTop)
          }
          if (rest > 0) {
            raw += rest
            sheetMoved = true
          }
        }
        place(rubberClamp(raw, min, max, sheetHeight()))
      }

      const onMove = (event: TouchEvent) => {
        if (mode === "idle" || mode === "aside") return
        const touch = event.touches[0]
        if (!touch) return
        if (mode === "pending") {
          const dx = touch.clientX - startX, dy = touch.clientY - startY
          if (Math.hypot(dx, dy) < 6) return
          // A sideways swipe (the chips, a card) is not a sheet drag.
          if (Math.abs(dx) > Math.abs(dy)) {
            mode = "aside"
            return
          }
          mode = "drag"
          node.classList.add("dragging")
          ;(document.activeElement as HTMLElement | null)?.blur?.()
          lastY = startY
        }
        event.preventDefault()
        consume(touch.clientY - lastY)
        lastY = touch.clientY
        tracker.add(event.timeStamp, touch.clientY)
      }

      const onEnd = (event: TouchEvent) => {
        if (mode !== "drag") {
          mode = "idle"
          return
        }
        mode = "idle"
        node.classList.remove("dragging")
        draggedAt = event.timeStamp
        const velocity = tracker.velocity(event.timeStamp)
        const atFull = offset <= 0.5 && offset >= -0.5
        // The list was what moved, at full: it coasts.
        if (!sheetMoved && atFull && fromContent) {
          if (Math.abs(velocity) > 0.05) {
            coast = { v: -velocity, last: performance.now() }
            run()
          }
          return
        }
        if (atFull && fromContent && velocity < 0) {
          // Pushed up into the list from below full: whatever speed is left scrolls it.
          coast = { v: -velocity, last: performance.now() }
          run()
          if (snap !== "full") {
            snap = "full"
            node.dataset.snap = "full"
            publish(visible("full"))
            Queue.offerUnsafe(queue, "full")
          }
          return
        }
        const target = nearestDetent(offset, velocity, SNAPS.map(offsetOf))
        let next = snapAt(target)
        // A clear flick always moves at least one step.
        if (next === snap && Math.abs(velocity) > 0.5) {
          const i = SNAPS.indexOf(snap) + (velocity < 0 ? 1 : -1)
          next = SNAPS[Math.max(0, Math.min(SNAPS.length - 1, i))]!
        }
        if (next !== "full") scroller()?.scrollTo({ top: 0 })
        if (next !== snap) buzz(HAPTIC.tick)
        settle(next, true, velocity)
        Queue.offerUnsafe(queue, next)
      }

      // A drag must not also click what the finger started on.
      const onClick = (event: MouseEvent) => {
        if (event.timeStamp - draggedAt < 350) {
          event.preventDefault()
          event.stopPropagation()
        }
      }

      const onResize = () => {
        measure()
        settle(snap, false)
      }
      // The header changes height (chips come and go): keep the peek edge on it.
      let peekHeight = 0
      const peekObserver = new ResizeObserver(() => {
        const h = peekBox()?.offsetHeight ?? 0
        if (h === peekHeight) return
        peekHeight = h
        measure()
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
            stop()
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
      measure()
      settle(snap, false)
      requestAnimationFrame(() => {
        measure()
        settle(snap, false)
      })

      yield* Stream.runForEach(changes, (args) =>
        Effect.sync(() => {
          if (mode === "drag" || args.snap === snap) return
          if (args.snap !== "full") scroller()?.scrollTo({ top: 0 })
          settle(args.snap, true)
        })).pipe(Effect.forkScoped)
    }))
)
