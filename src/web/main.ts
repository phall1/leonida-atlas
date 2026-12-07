import "./style.css"

// The page already shows the landing (written into index.html). Let the browser paint
// it before the app takes the main thread; the map itself starts when the landing gives way.
requestAnimationFrame(() => setTimeout(() => void import("./boot.ts"), 0))
