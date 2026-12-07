/**
 * The landing is static HTML in the page (`shell.ts`, written in at build
 * time), so it is on screen before any script and its tiles work as plain
 * links during start-up. This mount takes those same elements over once the
 * app is up: taps become app messages instead of page loads, the app opens
 * and closes it, and some tile lines go live (hunt progress, your chapter).
 *
 * Typing in the landing's search hands over to the map's search at once, in
 * the same keystroke, so the keyboard stays up and results appear as you
 * type. A tile tap morphs the tile's icon into the answer's header where the
 * browser has view transitions (and the player hasn't asked for less motion).
 */
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import { buzz, HAPTIC } from "./haptics.ts"
import type { IntentId } from "./shell.ts"

export type LandingEvent =
  | { readonly _tag: "Intent"; readonly intent: IntentId | "map" }
  | { readonly _tag: "Search"; readonly query: string }
  | { readonly _tag: "Typed"; readonly query: string }

const INTENT_IDS = new Set<string>(["cars", "scores", "flamingos", "plan", "map"])
const isIntent = (value: string | undefined): value is IntentId | "map" => value !== undefined && INTENT_IDS.has(value)

type ViewTransitionDoc = Document & { startViewTransition?: (update: () => Promise<void>) => { readonly ready: Promise<void>; readonly finished: Promise<void> } }
const canMorph = () =>
  typeof (document as ViewTransitionDoc).startViewTransition === "function" &&
  globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches !== true

export const AttachLanding = Mount.makeStream(
  "AttachLanding",
  { args: { open: Schema.Boolean, subs: Schema.Record(Schema.String, Schema.String) } },
  (_node: HTMLElement, initial, changes) =>
    Stream.callback<LandingEvent>(Effect.fnUntraced(function*(queue) {
      const landing = document.getElementById("landing")
      if (!landing) return
      const search = landing.querySelector<HTMLInputElement>("input[name=q]")
      /** Resolves a pending morph once the app has closed the landing. */
      let closed: (() => void) | undefined

      const setState = (open: boolean) => {
        const state = open ? "open" : "closed"
        landing.inert = !open
        if (landing.dataset.state === state) return
        landing.dataset.state = state
        // A deep link hid the landing before the app started; opening it again shows it.
        if (open) document.documentElement.classList.remove("deep")
        else if (search) {
          search.blur()
          search.value = ""
        }
      }

      const apply = (args: typeof initial) => {
        setState(args.open)
        if (!args.open && closed) {
          const done = closed
          closed = undefined
          // The view renders this update in a task; the snapshot is taken after it. (No rAF here:
          // rendering, and with it animation frames, is suspended while the update callback runs.)
          setTimeout(done, 0)
        }
        for (const [id, text] of Object.entries(args.subs)) {
          const el = landing.querySelector<HTMLElement>(`[data-sub="${id}"]`)
          if (el && el.textContent !== text) el.textContent = text
        }
      }

      const offerIntent = (intent: IntentId | "map", link: HTMLAnchorElement) => {
        const icon = link.querySelector<HTMLElement>("i")
        if (!canMorph() || !icon || intent === "map") {
          Queue.offerUnsafe(queue, { _tag: "Intent", intent })
          return
        }
        // The tile's icon and the answer's header icon share a name, one at a time.
        icon.style.viewTransitionName = "intent-icon"
        const transition = (document as ViewTransitionDoc).startViewTransition!(() =>
          new Promise<void>((resolve) => {
            const timer = setTimeout(() => {
              closed = undefined
              resolve()
            }, 400)
            closed = () => {
              clearTimeout(timer)
              resolve()
            }
            icon.style.viewTransitionName = ""
            document.documentElement.dataset.morph = intent
            Queue.offerUnsafe(queue, { _tag: "Intent", intent })
          })
        )
        const done = () => {
          delete document.documentElement.dataset.morph
        }
        // A skipped transition (another one started, the tab hid) still lands the update.
        transition.ready.catch(() => {})
        void transition.finished.then(done, done)
      }

      const onClick = (event: MouseEvent) => {
        if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
        const link = (event.target as Element | null)?.closest<HTMLAnchorElement>("a[data-intent]")
        const intent = link?.dataset.intent
        if (!link || !isIntent(intent)) return
        event.preventDefault()
        buzz(HAPTIC.tick)
        offerIntent(intent, link)
      }
      const onSubmit = (event: SubmitEvent) => {
        event.preventDefault()
        const query = search?.value.trim() ?? ""
        if (query === "") return
        Queue.offerUnsafe(queue, { _tag: "Search", query })
        if (search) search.value = ""
      }
      // The first keystroke moves the search to the map's sheet, in this same event so the keyboard stays.
      const onInput = () => {
        const query = search?.value ?? ""
        if (query.trim() === "") return
        const target = document.getElementById("atlas-search")
        // Uncover the map's search (the open landing hides it), then move focus there directly.
        landing.dataset.state = "closed"
        if (target instanceof HTMLInputElement) {
          target.value = query
          target.focus()
          target.setSelectionRange(query.length, query.length)
        }
        landing.inert = true
        if (search) search.value = ""
        Queue.offerUnsafe(queue, { _tag: "Typed", query })
      }

      yield* Effect.acquireRelease(
        Effect.sync(() => {
          landing.addEventListener("click", onClick)
          landing.addEventListener("submit", onSubmit)
          search?.addEventListener("input", onInput)
        }),
        () =>
          Effect.sync(() => {
            landing.removeEventListener("click", onClick)
            landing.removeEventListener("submit", onSubmit)
            search?.removeEventListener("input", onInput)
          })
      )
      apply(initial)
      yield* Stream.runForEach(changes, (args) => Effect.sync(() => apply(args))).pipe(Effect.forkScoped)
    }))
)
