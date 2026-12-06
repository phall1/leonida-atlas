import "./style.css"
import { constellation, project, type Feature, type Star } from "./sky.ts"

const element = <T extends Element>(selector: string) => document.querySelector<T>(selector)!
const sky = element<SVGSVGElement>("#sky")
const detail = element<HTMLElement>("#detail")
const list = element<HTMLElement>("#stars")
const count = element<HTMLElement>("#count")
const svg = "http://www.w3.org/2000/svg"
let stars: Array<Star> = []
let request = 0
const params = new URLSearchParams(location.search)
let seed = params.get("seed")?.slice(0, 80) || new Date().toISOString().slice(0, 10)

function node<K extends keyof HTMLElementTagNameMap>(tag: K, text: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag)
  el.textContent = text
  return el
}

async function select(star: Star) {
  const current = ++request
  detail.replaceChildren(node("p", "Reading the Atlas…"))
  try {
    const response = await fetch(`/api/v1/places/${encodeURIComponent(star.id)}`)
    if (!response.ok) throw new Error(`HTTP ${response.status}`)
    const data = await response.json() as {
      hit: { url: string; place: { name: string; area: Array<string>; hint?: string; description?: string; confidence: string; sources: Array<string>; position: { x: number; y: number } } }
      sources: Array<{ name: string; attribution: string }>
    }
    if (current !== request) return
    const place = data.hit.place
    const link = node("a", "Open sourced Atlas record ↗")
    link.href = data.hit.url
    const meta = `${place.area.join(", ") || "Area unknown"} · ${Math.round(place.position.x)}, ${Math.round(place.position.y)} game metres`
    detail.replaceChildren(node("p", "✦ SELECTED STAR"), node("h2", place.name), node("p", meta),
      node("p", place.hint || place.description || "No location hint recorded."), node("p", `Confidence: ${place.confidence} · Sources: ${data.sources.map((s) => s.attribution || s.name).join("; ") || place.sources.join(", ")}`), link)
  } catch {
    if (current === request) detail.replaceChildren(node("p", "Could not load this record. Please try the star again."))
  }
}

function render() {
  const chart = constellation(stars, seed)
  sky.replaceChildren()
  for (const [a, b] of chart.edges) {
    const line = document.createElementNS(svg, "line")
    for (const [key, value] of Object.entries({ x1: a.x, y1: a.y, x2: b.x, y2: b.y })) line.setAttribute(key, String(value))
    sky.appendChild(line)
  }
  for (const star of chart.stars) {
    const circle = document.createElementNS(svg, "circle")
    circle.setAttribute("cx", String(star.x))
    circle.setAttribute("cy", String(star.y))
    circle.setAttribute("r", "9")
    circle.setAttribute("tabindex", "0")
    circle.setAttribute("role", "button")
    circle.setAttribute("aria-label", `${star.name} (${star.id})`)
    circle.addEventListener("click", () => void select(star))
    circle.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") { event.preventDefault(); void select(star) }
    })
    sky.appendChild(circle)
  }
  list.replaceChildren(...chart.stars.map((star, i) => {
    const button = node("button", `${String(i + 1).padStart(2, "0")}  ${star.name} ↗`)
    button.type = "button"
    button.setAttribute("aria-label", `${star.name} (${star.id})`)
    button.addEventListener("click", () => { void select(star); detail.scrollIntoView({ behavior: "smooth", block: "nearest" }) })
    return button
  }))
  count.textContent = `${chart.stars.length} stars / ${stars.length} mapped · seed ${seed}`
}

element<HTMLButtonElement>("#shuffle").addEventListener("click", () => {
  seed = crypto.randomUUID().slice(0, 8)
  const url = new URL(location.href)
  url.searchParams.set("seed", seed)
  history.replaceState(null, "", url)
  request++
  detail.replaceChildren(node("p", "Choose a star to reveal its place in Leonida."))
  render()
})

try {
  const response = await fetch("/api/v1/layers/collectibles/features")
  if (!response.ok) throw new Error(`HTTP ${response.status}`)
  const data = await response.json() as { features: Array<Feature> }
  stars = project(data.features)
  if (!stars.length) throw new Error("No flamingos found")
  render()
} catch {
  count.textContent = "The sky is unavailable. Check your connection and reload."
}
