/**
 * Installs the service worker (`/sw.js`, built per deploy from
 * serviceWorker.ts) once the page has settled, and keeps an installed app
 * current: it checks for a new deploy whenever the app comes back to the
 * foreground, and if one took over while the map sat idle (sheet down, nothing
 * open, nothing typed), the page reloads quietly the next time it is shown. A
 * card, a search or a route in use is never reloaded from under the player.
 */

/** Nothing in use: the sheet is down, the address names nothing, and the search is empty. */
const idle = () => {
  const search = document.getElementById("atlas-search")
  return location.search === "" &&
    document.querySelector(".sheet")?.getAttribute("data-snap") === "peek" &&
    !(search instanceof HTMLInputElement && search.value !== "") &&
    // A route, a hunt or a position being picked.
    document.querySelector(".route, .target, .hud-pill") === null
}

export const registerServiceWorker = () => {
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) return
  const container = navigator.serviceWorker
  // A page loaded without a worker is current; the first worker to take it over is not an update.
  let current = container.controller === null
  let updated = false
  const start = () => {
    container.register("/sw.js", { scope: "/", updateViaCache: "none" }).then((registration) => {
      document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible") void registration.update().catch(() => {})
      })
      // The map packs download in the background, after the page has what it needs.
      void container.ready.then((ready) => whenIdle(() => ready.active?.postMessage("warm"), 8000))
    }).catch(() => {
      // No service worker (private mode, an old browser): the app works online as before.
    })
  }
  container.addEventListener("controllerchange", () => {
    if (current) current = false
    else updated = true
  })
  document.addEventListener("visibilitychange", () => {
    if (updated && document.visibilityState === "visible" && idle()) location.reload()
  })
  if (document.readyState === "complete") whenIdle(start)
  else addEventListener("load", () => whenIdle(start), { once: true })
}

/** Runs `f` when the main thread is idle (or after a few seconds at most). */
export const whenIdle = (f: () => void, timeout = 4000) => {
  const idle = (globalThis as { requestIdleCallback?: (f: () => void, o: { timeout: number }) => void }).requestIdleCallback
  if (idle) idle(f, { timeout })
  else setTimeout(f, Math.min(timeout, 1500))
}
