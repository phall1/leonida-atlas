/**
 * The landing is static HTML in the page (`shell.ts`, written in at build
 * time), so it is on screen before any script and its tiles work as plain
 * links during start-up. This mount takes those same elements over once the
 * app is up: taps become app messages instead of page loads, the app opens
 * and closes it, and some tile lines go live (hunt progress, your chapter).
 */
import { Effect, Queue, Schema, Stream } from "effect"
import { Mount } from "effect/ui"
import type { IntentId } from "./shell.ts"

export type LandingEvent =
  | { readonly _tag: "Intent"; readonly intent: IntentId | "map" }
  | { readonly _tag: "Search"; readonly query: string }

const INTENT_IDS = new Set<string>(["cars", "scores", "flamingos", "plan", "map"])
const isIntent = (value: string | undefined): value is IntentId | "map" => value !== undefined && INTENT_IDS.has(value)

export const AttachLanding = Mount.makeStream(
  "AttachLanding",
  { args: { open: Schema.Boolean, subs: Schema.Record(Schema.String, Schema.String) } },
  (_node: HTMLElement, initial, changes) =>
    Stream.callback<LandingEvent>(Effect.fnUntraced(function*(queue) {
      const landing = document.getElementById("landing")
      if (!landing) return
      const search = landing.querySelector<HTMLInputElement>("input[name=q]")

      const apply = (args: typeof initial) => {
        const state = args.open ? "open" : "closed"
        if (landing.dataset.state !== state) {
          landing.dataset.state = state
          landing.inert = !args.open
          // A deep link hid the landing before the app started; opening it again shows it.
          if (args.open) document.documentElement.classList.remove("deep")
          else search?.blur()
        }
        for (const [id, text] of Object.entries(args.subs)) {
          const el = landing.querySelector<HTMLElement>(`[data-sub="${id}"]`)
          if (el && el.textContent !== text) el.textContent = text
        }
      }

      const onClick = (event: MouseEvent) => {
        if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
        const link = (event.target as Element | null)?.closest<HTMLAnchorElement>("a[data-intent]")
        const intent = link?.dataset.intent
        if (!isIntent(intent)) return
        event.preventDefault()
        Queue.offerUnsafe(queue, { _tag: "Intent", intent })
      }
      const onSubmit = (event: SubmitEvent) => {
        event.preventDefault()
        const query = search?.value.trim() ?? ""
        if (query === "") return
        Queue.offerUnsafe(queue, { _tag: "Search", query })
        if (search) search.value = ""
      }

      yield* Effect.acquireRelease(
        Effect.sync(() => {
          landing.addEventListener("click", onClick)
          landing.addEventListener("submit", onSubmit)
        }),
        () =>
          Effect.sync(() => {
            landing.removeEventListener("click", onClick)
            landing.removeEventListener("submit", onSubmit)
          })
      )
      apply(initial)
      yield* Stream.runForEach(changes, (args) => Effect.sync(() => apply(args))).pipe(Effect.forkScoped)
    }))
)
