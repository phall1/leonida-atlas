/**
 * Static data the search will want, fetched before it is asked for: the
 * instant-search index (Find.ts) as soon as the search field takes focus,
 * and the four precomputed answers (IntentData.ts) once the page is idle.
 * One in-flight promise per URL, shared with the app's commands, so a tap
 * reuses whatever is already on its way. The built URLs are in the page
 * (`#atlas-assets`, written by vite.config.ts).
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

type Assets = { readonly intents: Partial<Record<IntentId, string>>; readonly index: string | null }
let assets: Assets | undefined

/** The built URLs written into the page; empty in a page without them (the dev server). */
const pageAssets = (): Assets => {
  if (assets) return assets
  try {
    const raw = JSON.parse(document.getElementById("atlas-assets")?.textContent ?? "null") as Partial<Assets> | null
    assets = { intents: raw?.intents ?? {}, index: typeof raw?.index === "string" ? raw.index : null }
  } catch {
    assets = { intents: {}, index: null }
  }
  return assets
}

/** The built URL of an intent's precomputed answers. */
export const intentUrl = (intent: IntentId): string | undefined => pageAssets().intents[intent]

let index: Promise<Index> | undefined

/** The instant-search index, fetched once and built on first use. */
export const findIndex = (): Promise<Index> => {
  const url = pageAssets().index
  if (!url) return Promise.reject(new Error("No search index in this build"))
  index ??= fetchJson(url).then((data) => makeIndex(data as IndexData))
  index.catch(() => {
    index = undefined
  })
  return index
}

export const prefetchData = () => {
  // Typing will want the index: start it at the search field's first focus.
  document.addEventListener("focusin", (event) => {
    if ((event.target as Element | null)?.id === "atlas-search") void findIndex().catch(() => {})
  })
  whenIdle(() => {
    const { intents, index: url } = pageAssets()
    for (const src of Object.values(intents)) if (src) fetchJson(src).catch(() => {})
    if (url) fetchJson(url).catch(() => {})
  }, 3000)
}
