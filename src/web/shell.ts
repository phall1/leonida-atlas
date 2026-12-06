/**
 * What the static first paint (`shell.svg`, inlined by Vite) and the live map
 * share, so the map takes over without a jump: the island's bounds, where it
 * sits on screen, and the palette.
 */

/** Things players come here for, in their words. Each runs as a search. */
export const CHIPS: ReadonlyArray<{ readonly label: string; readonly query: string }> = [
  { label: "fast car", query: "fast car" },
  { label: "rob a store", query: "rob a store" },
  { label: "flamingos", query: "flamingos" },
  { label: "gun store", query: "gun store" },
  { label: "bank job", query: "bank" },
  { label: "treasure", query: "treasure" },
  { label: "legendary animals", query: "legendary" },
  { label: "UFO", query: "ufo" },
  { label: "stunt jumps", query: "stunt jumps" },
  { label: "mod shop", query: "mod shop" },
  { label: "luxury watches", query: "watches" },
  { label: "safehouse", query: "safehouse" }
]

/** The traced island's extent in game metres (public/basemap/meta.json). */
export const SHELL_BOUNDS = { minX: -9600, minY: -7936, maxX: 2432, maxY: 9472 } as const

/** The tiled area: the island plus a margin of sea. Every tile in it exists (sea tiles are empty files). */
export const TILE_BOUNDS = { minX: SHELL_BOUNDS.minX - 2000, minY: SHELL_BOUNDS.minY - 2000, maxX: SHELL_BOUNDS.maxX + 2000, maxY: SHELL_BOUNDS.maxY + 2000 } as const

/** Breakpoint between the phone bottom sheet and the desktop side panel (Tailwind `sm`). */
export const DESKTOP_MIN_WIDTH = 640

/** Space kept clear around the island in the first view: beside the panel on desktop, above the sheet on phones. */
export const FIT_PADDING = {
  desktop: { top: 28, right: 72, bottom: 28, left: 440 },
  phone: { top: 20, right: 16, bottom: 132, left: 16 }
} as const

export const SHELL_COLORS = {
  water: "#0a1822",
  land: "#1a242b",
  urban: "#222d36",
  green: "#172b22",
  sand: "#34322a",
  wetland: "#16302c",
  road: "#c39a55",
  minor: "#3d4b54",
  path: "#334149"
} as const

/** The CSS that places the inline SVG exactly where the map will fit the island. */
export const shellCss = () => {
  const box = (p: { top: number; right: number; bottom: number; left: number }) =>
    `top:${p.top}px;right:${p.right}px;bottom:${p.bottom}px;left:${p.left}px`
  return [
    `#shell{position:fixed;inset:0;z-index:1;pointer-events:none;background:${SHELL_COLORS.water}}`,
    `#shell svg{position:absolute;${box(FIT_PADDING.phone)};width:calc(100% - ${FIT_PADDING.phone.left + FIT_PADDING.phone.right}px);height:calc(100% - ${FIT_PADDING.phone.top + FIT_PADDING.phone.bottom}px)}`,
    `@media (min-width:${DESKTOP_MIN_WIDTH}px){#shell svg{${box(FIT_PADDING.desktop)};width:calc(100% - ${FIT_PADDING.desktop.left + FIT_PADDING.desktop.right}px);height:calc(100% - ${FIT_PADDING.desktop.top + FIT_PADDING.desktop.bottom}px)}}`,
    // The panel, drawn where the app's panel will be (the sheet at peek, or the side panel), so nothing moves when it arrives.
    `.sp{position:absolute;left:0;right:0;bottom:0;height:calc(136px + env(safe-area-inset-bottom));box-sizing:border-box;padding:28px 12px 0;background:linear-gradient(180deg,#142230 0,#0c161e 150px);box-shadow:inset 0 1px 0 rgba(255,255,255,.09),0 -18px 48px rgba(0,0,0,.55);border-radius:22px 22px 0 0;font-family:ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif}`,
    `.sp:before{content:"";position:absolute;left:50%;top:9px;width:38px;height:5px;margin-left:-19px;border-radius:3px;background:rgba(255,255,255,.26)}`,
    `.sp-h{display:none}`,
    `.sp-r{display:flex;gap:8px}.sp-b{flex:none;width:48px;box-sizing:border-box;border:1.5px solid rgba(255,255,255,.1);border-radius:14px;background:rgba(255,255,255,.04)}`,
    `.sp-i{flex:1;height:48px;box-sizing:border-box;display:flex;align-items:center;padding:0 14px 0 44px;border:1.5px solid rgba(255,255,255,.1);border-radius:14px;background:rgba(0,0,0,.32);color:#6b7b88;font-size:16px}`,
    `.sp-c{display:flex;gap:6px;margin-top:11px;overflow:hidden}`,
    `.sp-c span{flex:none;display:flex;align-items:center;height:34px;box-sizing:border-box;padding:0 14px;border:1px solid rgba(255,255,255,.1);border-radius:999px;background:rgba(255,255,255,.045);color:#cfd8df;font-size:14px}`,
    `@media (min-width:${DESKTOP_MIN_WIDTH}px){.sp{left:12px;top:12px;bottom:12px;width:400px;height:auto;padding:12px;border:1px solid rgba(255,255,255,.08);border-radius:20px}.sp:before{display:none}` +
    `.sp-h{display:flex;align-items:center;gap:10px;height:20px;margin:0 4px 12px;color:#fff;font-size:13px;font-weight:700;letter-spacing:.2em;text-transform:uppercase}` +
    `.sp-h i{width:9px;height:9px;transform:rotate(45deg);background:linear-gradient(135deg,#ff4fa3,#3ad6ff)}.sp-i{font-size:14px;height:44px}.sp-b{width:44px}}`
  ].join("")
}

/** The static first paint: the island and an empty panel. */
export const shellHtml = (svg: string, hint: string, chips: ReadonlyArray<string>) =>
  `<div id="shell" aria-hidden="true">${svg}<div class="sp"><div class="sp-h"><i></i>Leonida Atlas</div>` +
  `<div class="sp-r"><div class="sp-i">Try “${hint}”</div><div class="sp-b"></div></div><div class="sp-c">${chips.map((c) => `<span>${c}</span>`).join("")}</div></div></div>`

const METRES_PER_DEGREE = 111_319.490_793 // keep in sync with src/domain/World.ts

/**
 * An inline script for the page head: works out which tiles and glyphs the
 * first view needs (the island fitted to this window, as the map will do) and
 * preloads them, so they are in the HTTP cache by the time MapLibre asks.
 */
export const preloadScript = (version: string, font: string) => {
  const b = [SHELL_BOUNDS.minX, SHELL_BOUNDS.minY, SHELL_BOUNDS.maxX, SHELL_BOUNDS.maxY].map((v) => +(v / METRES_PER_DEGREE).toFixed(6))
  return `(function(){var d=document,w=innerWidth,h=innerHeight,p=w<${DESKTOP_MIN_WIDTH}?${JSON.stringify(FIT_PADDING.phone)}:${JSON.stringify(FIT_PADDING.desktop)},b=${JSON.stringify(b)},` +
    `s=Math.min((w-p.left-p.right)/(b[2]-b[0]),(h-p.top-p.bottom)/(b[3]-b[1])),z=Math.max(9,Math.min(16,Math.floor(Math.log2(s*360/512)))),n=Math.pow(2,z),` +
    `X=function(l){return Math.floor((l+180)/360*n)},Y=function(a){var r=a*Math.PI/180;return Math.floor((1-Math.log(Math.tan(r)+1/Math.cos(r))/Math.PI)/2*n)},` +
    `L=function(u){var l=d.createElement("link");l.rel="preload";l.as="fetch";l.crossOrigin="anonymous";l.href=u;d.head.appendChild(l)};` +
    `for(var x=X(b[0]);x<=X(b[2]);x++)for(var y=Y(b[3]);y<=Y(b[1]);y++)L("/tiles/"+z+"/"+x+"/"+y+".pbf?v=${version}");` +
    `L(${JSON.stringify(`/fonts/${encodeURIComponent(font)}/0-255.pbf`)})})()`
}
