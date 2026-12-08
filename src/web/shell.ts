/**
 * The first paint, written into index.html at build time (vite.config.ts):
 * the island, drawn from our own traced basemap (`shell.svg`, from
 * `scripts/build-shell.ts`), and the panel as it will arrive: the sheet at
 * its lowest, holding one search field. The live map draws over the island
 * at exactly the same place, then this is removed (Map.ts). There is no
 * landing: the map is the first view.
 */
import type { Tone } from "../domain/Atlas.ts"

/** The traced island's extent in game metres (public/basemap/meta.json). */
export const SHELL_BOUNDS = { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 } as const

/** The mapped area: the island plus a margin of sea; the camera stays over it. */
export const MAP_BOUNDS = { minX: SHELL_BOUNDS.minX - 2000, minY: SHELL_BOUNDS.minY - 2000, maxX: SHELL_BOUNDS.maxX + 2000, maxY: SHELL_BOUNDS.maxY + 2000 } as const

/** Breakpoint between the phone bottom sheet and the desktop side panel (Tailwind `sm`). */
export const DESKTOP_MIN_WIDTH = 640

/** Space kept clear around the island in the first map view: beside the panel on desktop, between the HUD and the sheet on phones. */
export const FIT_PADDING = {
  desktop: { top: 28, right: 72, bottom: 28, left: 440 },
  phone: { top: 64, right: 6, bottom: 104, left: 6 }
} as const

/** The 3D world (/3d/), opened at a view over Vice City at golden hour. */
export const FLY_HREF = "/3d/#3900,600,1300,1.05,1.32,18.70"

/** The flamingo hunt; its total comes from the catalog once the app is up. */
export const FLAMINGOS = { category: "cocaine-flamingos", total: 125 } as const

export type IntentId = "cars" | "scores" | "flamingos" | "plan"

/** Line icons (24-unit, stroked). */
const ICON: Record<"fly" | "share", string> = {
  // Play.
  fly: `<path d="M8.5 6.2v11.6l9.4-5.8z" fill="currentColor"/>`,
  // An arrow out of a tray.
  share: `<path d="M12 3.5v11"/><path d="M7.8 7.6 12 3.4l4.2 4.2"/><path d="M5.5 11.5v6.6a2.4 2.4 0 0 0 2.4 2.4h8.2a2.4 2.4 0 0 0 2.4-2.4v-6.6"/>`
}

export const icon = (name: keyof typeof ICON, size = 24) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[name]}</svg>`

/** The same icon as a CSS mask (`.ico`), so it takes the text colour where markup can't be injected. */
export const iconMask = (name: keyof typeof ICON) => `--ico:url("data:image/svg+xml,${encodeURIComponent(icon(name))}")`

/**
 * The four precomputed answers (IntentData.ts), offered as suggestions under
 * the search. `tone` is the answer's category tone (DESIGN.md, "Category colour"); its places are marked in the signal colour on the map.
 */
export const INTENTS: ReadonlyArray<{ readonly id: IntentId; readonly tone: Tone }> = [
  { id: "cars", tone: "slate" },
  { id: "scores", tone: "clay" },
  { id: "flamingos", tone: "brass" },
  { id: "plan", tone: "sage" }
]

/** The search field's placeholder, here and in the app. */
export const SEARCH_PLACEHOLDER = "Search Leonida"

/** Query parameters that open something straight away (a place, a search, an answer, a camera from the 3D world). */
export const DEEP_PARAMS = ["place", "q", "intent", "map", "at"] as const

/** What the build hands the page: where the precomputed answers and the search index were emitted. */
export type FirstPaintAssets = {
  readonly intents?: Partial<Record<IntentId, string>>
  /** The instant-search index (Find.ts). */
  readonly searchIndex?: string
}

/** The built URLs the app reads at start (Prefetch.ts), as JSON in the page. */
export const assetsScript = (assets: FirstPaintAssets) =>
  `<script id="atlas-assets" type="application/json">${JSON.stringify({ intents: assets.intents ?? {}, index: assets.searchIndex ?? null }).replace(/</g, "\\u003c")}</script>`

/** The island and the panel as it will arrive (sheet at its lowest, or the side panel), until the map draws. */
export const shellHtml = (svg: string) =>
  `<div id="shell" aria-hidden="true">${svg}<div class="sp"><div class="sp-r"><div class="sp-i">${SEARCH_PLACEHOLDER}</div><div class="sp-b"></div></div></div></div>`

/** Phone peek: the handle (28) and the search row (48) over 12 of padding. Sheet.ts measures the real one. */
export const PEEK_HEIGHT = 88

const box = (p: { readonly top: number; readonly right: number; readonly bottom: number; readonly left: number }) =>
  `top:${p.top}px;right:${p.right}px;bottom:${p.bottom}px;left:${p.left}px;width:calc(100% - ${p.left + p.right}px);height:calc(100% - ${p.top + p.bottom}px)`

/** The search field's magnifier, as style.css draws it in the app's field: a mask in the muted text colour. */
const SEARCH_GLYPH = `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cpath fill='none' stroke='%23000' stroke-width='2.2' stroke-linecap='round' d='M10.5 4a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13zM15.5 15.5 20 20'/%3E%3C/svg%3E")`

/**
 * First-paint CSS: the island exactly where the map will fit it, and the
 * panel where the app's will be. Every colour is a theme custom property
 * (src/theme/css.ts, inlined just before this), so the first paint is
 * already in the chosen theme.
 */
export const shellCss = () =>
  [
    `#shell{position:fixed;inset:0;z-index:1;pointer-events:none;background:var(--map-water)}`,
    `#shell svg{position:absolute;${box(FIT_PADDING.phone)}}`,
    `#shell .sl{fill:var(--map-land)}#shell .sg{fill:var(--map-vegetation)}#shell .su{fill:var(--map-urban)}#shell .sr{stroke:var(--map-road)}`,
    // Under the app the server-rendered summary is not seen; it stays in the page for crawlers and agents.
    `#about{visibility:hidden}`,
    `.sp{position:absolute;left:0;right:0;bottom:0;height:calc(${PEEK_HEIGHT}px + env(safe-area-inset-bottom));box-sizing:border-box;padding:28px 12px 0;background:var(--sheet);box-shadow:inset 0 1px 0 var(--lit);border-radius:var(--radius-sheet) var(--radius-sheet) 0 0}`,
    // The grab handle, as Sheet.ts draws it.
    `.sp:before{content:"";position:absolute;left:50%;top:9px;width:36px;height:5px;margin-left:-18px;border-radius:3px;background:var(--rule-strong)}`,
    `.sp-r{display:flex;gap:8px}.sp-b{flex:none;width:48px;height:48px;box-sizing:border-box;border:1px solid var(--rule);border-radius:var(--radius-plate);background:var(--raised)}`,
    `.sp-i{position:relative;flex:1;height:48px;box-sizing:border-box;display:flex;align-items:center;padding:0 14px 0 44px;border:1px solid var(--rule);border-radius:var(--radius-plate);background:var(--raised);color:var(--muted);font:16px ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif}`,
    `.sp-i:before{content:"";position:absolute;left:14px;top:calc(50% - 9.5px);width:19px;height:19px;background:var(--muted);-webkit-mask:${SEARCH_GLYPH} center/19px no-repeat;mask:${SEARCH_GLYPH} center/19px no-repeat}`,
    `@media (min-width:${DESKTOP_MIN_WIDTH}px){#shell svg{${box(FIT_PADDING.desktop)}}` +
      `.sp{left:12px;top:12px;bottom:12px;width:400px;height:auto;padding:12px;border:1px solid var(--rule);border-radius:var(--radius-panel)}.sp:before{display:none}` +
      `.sp-r{margin-top:32px}.sp-i{height:44px;font-size:14px}.sp-b{width:44px;height:44px}}`
  ].join("")
