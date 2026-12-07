import "./style.css"

// The page already shows the island and the search field (written into index.html). The
// app (and the map engine's start-up, a long task) waits until that first paint is on
// screen, so the page paints before the main thread is taken; then the live map draws over the island.
let started = false
const start = () => {
  if (started) return
  started = true
  setTimeout(() => void import("./boot.ts"), 0)
}
const painted = () => performance.getEntriesByType("paint").some((e) => e.name === "first-contentful-paint")
if (painted()) start()
else {
  try {
    new PerformanceObserver((list, observer) => {
      if (list.getEntries().some((e) => e.name === "first-contentful-paint")) {
        observer.disconnect()
        start()
      }
    }).observe({ type: "paint", buffered: true })
  } catch {
    // No paint timing here: fall back to the next frame.
  }
  // Never wait long: a page that paints nothing contentful (or an old browser) starts anyway.
  requestAnimationFrame(() => setTimeout(start, 250))
}
