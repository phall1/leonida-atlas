/**
 * Static data the landing will want, fetched before it is asked for: the
 * four intent answers (IntentData.ts) when a finger lands on a tile, a mouse
 * hovers one, or the page goes idle; and the instant-search index (Find.ts)
 * once the first paint is done. One in-flight promise per URL, shared with
 * the app's commands, so a tap reuses whatever is already on its way.
 */
import { type Index, type IndexData, makeIndex } from "./Find.ts"
import { whenIdle } from "./pwa.ts"
import type { IntentId } from "./shell.ts"

const inflight = new Map<string, Promise<unknown>>()

export const fetchJson = (url: string): Promise<unknown> => {
  let pending = inflight.get(url)
  if (!pending) {
    pending = fetch(url).then((response) => {
      if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`)
      return response.json() as Promise<unknown>
    })
    // A failure is not remembered: the next ask tries again.
    pending.catch(() => inflight.delete(url))
    inflight.set(url, pending)
  }
  return pending
}

/** The built URL of an intent's answers, written on its landing tile. */
export const intentUrl = (intent: IntentId): string | undefined =>
  document.querySelector<HTMLElement>(`#landing [data-intent="${intent}"]`)?.dataset.src

let index: Promise<Index> | undefined

/** The instant-search index, fetched once and built on first use. */
export const findIndex = (): Promise<Index> => {
  const url = document.getElementById("landing")?.dataset.index
  if (!url) return Promise.reject(new Error("No search index in this build"))
  index ??= fetchJson(url).then((data) => makeIndex(data as IndexData))
  index.catch(() => {
    index = undefined
  })
  return index
}

export const prefetchLanding = () => {
  const landing = document.getElementById("landing")
  if (!landing) return
  const warm = (event: Event) => {
    const src = (event.target as Element | null)?.closest<HTMLElement>("[data-src]")?.dataset.src
    if (src) fetchJson(src).catch(() => {})
  }
  landing.addEventListener("pointerdown", warm, { passive: true })
  landing.addEventListener("pointerover", warm, { passive: true })
  // Typing on the landing will want the index: start it at the first focus.
  landing.addEventListener("focusin", () => void findIndex().catch(() => {}), { once: true })
  whenIdle(() => {
    for (const tile of landing.querySelectorAll<HTMLElement>("[data-src]")) fetchJson(tile.dataset.src!).catch(() => {})
    const url = landing.dataset.index
    if (url) fetchJson(url).catch(() => {})
  }, 3000)
}
