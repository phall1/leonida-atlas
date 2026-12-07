import "./style.css"

// The page already shows the island (the inline shell). Let the browser paint
// it before the app (and the world pack, preloaded in parallel) take the main thread.
requestAnimationFrame(() => setTimeout(() => void import("./boot.ts"), 0))
