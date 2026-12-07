/**
 * The first paint, written into index.html at build time (vite.config.ts):
 * the landing (a golden-hour render of Vice City from our own 3D world, the
 * wordmark, one search field and four answers) and, for deep links, a
 * quiet placeholder of the map's panel. Everything here works before any
 * script: tiles are links (`/?intent=cars`) and the search is a GET form
 * (`/?q=…`), so a tap during start-up still lands where it meant to. Once
 * the app is up, `AttachLanding` (Landing.ts) takes the same elements over.
 */

/** The traced island's extent in game metres (public/basemap/meta.json). */
export const SHELL_BOUNDS = { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 } as const

/** The mapped area: the island plus a margin of sea; the camera stays over it. */
export const MAP_BOUNDS = { minX: SHELL_BOUNDS.minX - 2000, minY: SHELL_BOUNDS.minY - 2000, maxX: SHELL_BOUNDS.maxX + 2000, maxY: SHELL_BOUNDS.maxY + 2000 } as const

/** Breakpoint between the phone bottom sheet and the desktop side panel (Tailwind `sm`). */
export const DESKTOP_MIN_WIDTH = 640

/** Space kept clear around the island in the first map view: beside the panel on desktop, between the HUD and the sheet on phones. */
export const FIT_PADDING = {
  desktop: { top: 28, right: 72, bottom: 28, left: 440 },
  phone: { top: 64, right: 6, bottom: 150, left: 6 }
} as const

/** The map at night (DESIGN.md): mangrove-black water, warm dark land, sodium-lit highways. */
export const MAP_COLORS = {
  water: "#0a1416",
  land: "#1a211d",
  urban: "#212a26",
  green: "#162619",
  sand: "#3a3527",
  wetland: "#13282a",
  road: "#c79a5b",
  minor: "#3e4a45",
  path: "#34403b"
} as const

/** The 3D world (/3d/) at the hero's exact view and hour, so "Fly over" continues the picture. */
export const FLY_HREF = "/3d/#3900,600,1300,1.05,1.32,18.70"

/** The flamingo hunt the landing offers; its total comes from the catalog once the app is up. */
export const FLAMINGOS = { category: "cocaine-flamingos", total: 125 } as const

export type IntentId = "cars" | "scores" | "flamingos" | "plan"

/** Line icons (24-unit, stroked), drawn for the landing and the chips. */
const ICON: Record<IntentId | "map" | "fly" | "share" | "recent", string> = {
  // A speedometer with the needle near the top.
  cars: `<path d="M4.2 17.5a8.6 8.6 0 1 1 15.6 0"/><path d="M12 14.2l4.6-4.9"/><circle cx="12" cy="14.6" r="1.4" fill="currentColor" stroke="none"/>`,
  // A vault door: body, dial and handle spokes.
  scores: `<rect x="3.5" y="4.5" width="17" height="14.5" rx="2.6"/><circle cx="12" cy="11.7" r="3.6"/><path d="M12 8.1v1.4M12 14v1.3M8.4 11.7h1.4M14.2 11.7h1.4M7 19v1.5M17 19v1.5"/>`,
  // A flamingo on one leg.
  flamingos: `<path d="M15.6 4.8c-1.7-1.4-4.2-.3-4 1.9.2 1.8 2.3 2.7 2.3 4.7 0 1.6-1.3 2.4-2.9 2.4"/><path d="M15.6 4.8l2 1.6-1.3.6"/><path d="M11 13.8c-2.7 0-5-1.2-6-3.2 2.4 0 4.6-.5 6.8.4 1.9.8 2.7 2.4 2 3.6-.5.8-1.6 1.2-2.8 1.2"/><path d="M11 15.8v5M11 18l2.2-1.4"/>`,
  // A compass: what to do next.
  plan: `<circle cx="12" cy="12" r="8.6"/><path d="M14.9 9.1l-1.6 4.2-4.2 1.6 1.6-4.2z" fill="currentColor"/>`,
  // A folded map.
  map: `<path d="M3.5 6.2l5.4-2 6.2 2 5.4-2v13.6l-5.4 2-6.2-2-5.4 2z"/><path d="M8.9 4.2v13.6M15.1 6.2v13.6"/>`,
  // Play.
  fly: `<path d="M8.5 6.2v11.6l9.4-5.8z" fill="currentColor"/>`,
  // An arrow out of a tray.
  share: `<path d="M12 3.5v11"/><path d="M7.8 7.6 12 3.4l4.2 4.2"/><path d="M5.5 11.5v6.6a2.4 2.4 0 0 0 2.4 2.4h8.2a2.4 2.4 0 0 0 2.4-2.4v-6.6"/>`,
  // A clock: searched before.
  recent: `<circle cx="12" cy="12" r="8.4"/><path d="M12 7.6V12l3 1.9"/>`
}

export const icon = (name: keyof typeof ICON, size = 24) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[name]}</svg>`

/** The same icon as a CSS mask (`.ico`), so it takes the text colour where markup can't be injected. */
export const iconMask = (name: keyof typeof ICON) => `--ico:url("data:image/svg+xml,${encodeURIComponent(icon(name))}")`

/** The four things players come for, in their words. `sub` is the static line; the app makes some live. */
export const INTENTS: ReadonlyArray<{ readonly id: IntentId; readonly title: string; readonly sub: string; readonly color: string }> = [
  { id: "cars", title: "Fastest cars", sub: "Ranked by speed", color: "#ffb05c" },
  { id: "scores", title: "Biggest scores", sub: "Banks, vaults, safes", color: "#ff6a6a" },
  { id: "flamingos", title: "Cocaine flamingos", sub: `${FLAMINGOS.total} to find`, color: "#ff7cc3" },
  { id: "plan", title: "What can I do?", sub: "Plan by chapter", color: "#7fd1b9" }
]

/**
 * The line under an answer's title, saying what its number counts, so the
 * number never stands alone ("441 cars, ranked by speed"). Without a number,
 * the intent's static line. `found` is the flamingo hunt's progress; `chapter`
 * the chapter the player has planned for, if any.
 */
export const answerSub = (id: IntentId, figure: number | undefined, progress: { readonly found?: number; readonly chapter?: number | null } = {}): string => {
  const fallback = INTENTS.find((t) => t.id === id)?.sub ?? ""
  if (figure === undefined) return fallback
  const n = figure.toLocaleString("en-US")
  switch (id) {
    case "cars": return `${n} cars, ranked by speed`
    case "scores": return `${n} targets, ranked by take`
    case "flamingos": return `Found ${(progress.found ?? 0).toLocaleString("en-US")} of ${n}`
    case "plan": return progress.chapter != null ? `Chapter ${progress.chapter} of ${n}, planned` : `${n} chapters, planned`
  }
}

/** Other searches offered as chips under the map's search field. */
export const CHIPS: ReadonlyArray<{ readonly label: string; readonly query: string }> = [
  { label: "gun store", query: "gun store" },
  { label: "treasure", query: "treasure" },
  { label: "legendary animals", query: "legendary" },
  { label: "UFO", query: "ufo" },
  { label: "stunt jumps", query: "stunt jumps" },
  { label: "mod shop", query: "mod shop" },
  { label: "luxury watches", query: "watches" },
  { label: "safehouse", query: "safehouse" }
]

/** Query parameters that open the map directly, skipping the landing. */
export const DEEP_PARAMS = ["place", "q", "intent", "map"] as const

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;")

/** One hero picture as built: AVIF and WebP `srcset`s, and the WebP fallback. */
export type HeroSet = { readonly avif: string; readonly webp: string; readonly src: string; readonly width: number; readonly height: number }

/** What the build hands the landing: the hero renders, and the precomputed intent answers (IntentData.ts). */
export type LandingAssets = {
  readonly hero: { readonly tall: HeroSet; readonly wide: HeroSet }
  readonly intents?: Partial<Record<IntentId, string>>
  /** The number each intent leads with (its answer's size), read from the precomputed answers. */
  readonly figures?: Partial<Record<IntentId, number>>
  /** The instant-search index (Find.ts), loaded after the first paint. */
  readonly searchIndex?: string
}

const WIDE = `(min-width:${DESKTOP_MIN_WIDTH}px)`

/** The hero `<picture>`: AVIF, then WebP, each sized to the screen; the tall render on phones, the wide one from 640px. */
export const heroHtml = ({ tall, wide }: LandingAssets["hero"]) =>
  `<picture class="hero">` +
  `<source media="${WIDE}" type="image/avif" srcset="${wide.avif}" sizes="100vw" />` +
  `<source media="${WIDE}" type="image/webp" srcset="${wide.webp}" sizes="100vw" />` +
  `<source type="image/avif" srcset="${tall.avif}" sizes="100vw" />` +
  `<img src="${tall.src}" srcset="${tall.webp}" sizes="100vw" width="${tall.width}" height="${tall.height}" alt="" fetchpriority="high" decoding="async" />` +
  `</picture>`

/**
 * The number an intent's precomputed answer leads with: how many cars are
 * ranked, how many scores, how many flamingos, how many chapters planned.
 * Unknown shapes give nothing, and the row shows no number.
 */
export const intentFigure = (id: IntentId, answer: unknown): number | undefined => {
  const a = answer as { page?: { total?: unknown }; chapters?: unknown } | null
  const n = id === "cars" || id === "scores" ? a?.page?.total
    : id === "flamingos" ? FLAMINGOS.total
    : Array.isArray(a?.chapters) ? a.chapters.length : undefined
  return typeof n === "number" && Number.isFinite(n) && n > 0 ? n : undefined
}

/**
 * The landing: the render, the name, a search field, then the four answers as
 * a ranked list (each led by its number, set large), one primary action, and
 * text links. No cards: rows and rules (DESIGN.md).
 */
export const landingHtml = (assets: LandingAssets) =>
  `<section id="landing" class="landing" data-state="open" aria-label="Leonida Atlas"${assets.searchIndex ? ` data-index="${assets.searchIndex}"` : ""}>` +
  heroHtml(assets.hero) +
  `<div class="ld">` +
  `<header class="ld-top"><p class="wm">Leonida Atlas</p><p class="ld-sub">Every known place in GTA VI</p></header>` +
  `<div class="ld-main">` +
  `<form class="ld-search" action="/" method="get" role="search">` +
  `<input name="q" type="search" enterkeyhint="search" autocomplete="off" placeholder="Search places, cars, scores" aria-label="Search Leonida" />` +
  `</form>` +
  `<nav class="answers" aria-label="Start here">` +
  INTENTS.map((t) => {
    const src = assets.intents?.[t.id]
    const n = assets.figures?.[t.id]
    return `<a class="answer" href="/?intent=${t.id}" data-intent="${t.id}"${src ? ` data-src="${src}"` : ""} style="--c:${t.color}">` +
      `<span class="answer-n">${n === undefined ? "" : n.toLocaleString("en-US")}</span>` +
      `<span class="answer-t"><b>${escape(t.title)}</b><span data-sub="${t.id}">${escape(answerSub(t.id, n))}</span></span></a>`
  }).join("") +
  `</nav>` +
  `<a class="go" href="/?map" data-intent="map">Open the map</a>` +
  `<p class="ld-foot"><a href="${FLY_HREF}">Fly over Vice City</a><a href="/about">About</a><a href="/api/docs">API</a><a href="/llms.txt">For AI agents</a></p>` +
  `</div></div></section>`

/** Before the body paints: a deep link (`?place=`, `?q=`…) goes straight to the map, so the landing never flashes. */
export const deepLinkScript = () =>
  `<script>if(/[?&](${DEEP_PARAMS.join("|")})(=|&|$)/.test(location.search))document.documentElement.classList.add("deep")</script>`

/** The map's panel as it will arrive (sheet at peek, or the side panel), shown under deep links until the map draws. */
export const shellHtml = () =>
  `<div id="shell" aria-hidden="true"><div class="sp"><div class="sp-r"><div class="sp-i"></div><div class="sp-b"></div></div></div></div>`

/** First-paint CSS for the deep-link placeholder; the landing's own CSS is in style.css (inlined with it). */
export const shellCss = () =>
  [
    `#shell{position:fixed;inset:0;z-index:1;pointer-events:none;background:${MAP_COLORS.water}}`,
    `html:not(.deep) #shell{display:none}html.deep #landing{display:none}`,
    // Under the open landing nothing shows, so nothing there is painted: on a slow GPU that is most of the first frame.
    `html:not(.deep) #landing[data-state=open]~#about,html:not(.deep) #landing[data-state=open]~#app{visibility:hidden}`,
    `.sp{position:absolute;left:0;right:0;bottom:0;height:calc(136px + env(safe-area-inset-bottom));box-sizing:border-box;padding:28px 12px 0;background:#121b18;box-shadow:inset 0 1px 0 rgba(241,234,220,.1);border-radius:20px 20px 0 0}`,
    `.sp-r{display:flex;gap:8px}.sp-b{flex:none;width:48px;height:48px;border-radius:6px;background:#1b2622}`,
    `.sp-i{flex:1;height:48px;border-radius:6px;background:#1b2622}`,
    `@media (min-width:${DESKTOP_MIN_WIDTH}px){.sp{left:12px;top:12px;bottom:12px;width:400px;height:auto;padding:12px;border-radius:12px}}`
  ].join("")
