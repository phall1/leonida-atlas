import tailwindcss from "@tailwindcss/vite"
import { createHash } from "node:crypto"
import { existsSync, readFileSync } from "node:fs"
import { defineConfig, type Plugin, type Rolldown } from "vite"
import { markSvg, splashLinks } from "./src/web/brand.ts"
import { buildIndexData } from "./src/web/Find.ts"
import { INTENT_BUNDLE_DIR } from "./src/web/IntentData.ts"
import { serviceWorkerSource } from "./src/web/serviceWorker.ts"
import { deepLinkScript, DESKTOP_MIN_WIDTH, type HeroSet, INTENTS, intentFigure, landingHtml, shellCss, shellHtml } from "./src/web/shell.ts"
import world from "./src/web/world.json" with { type: "json" }
import placeholders from "./src/web/hero/placeholders.json" with { type: "json" }

const read = (path: string) => readFileSync(new URL(path, import.meta.url))

/** The hero renders (our own 3D world at golden hour) at each width, as AVIF and WebP. */
const HERO = {
  tall: { widths: [480, 780], height: (w: number) => Math.round(w * 1688 / 780) },
  wide: { widths: [960, 1280, 1680], height: (w: number) => Math.round(w * 1050 / 1680) }
} as const
type HeroKey = keyof typeof HERO
/** Precached by the service worker: the likeliest renders for a phone and a desktop. */
const HERO_OFFLINE = ["hero-tall-780.avif", "hero-wide-1280.avif"]

const atlasJson = () => JSON.parse(read("./data/atlas.json").toString("utf8")) as Parameters<typeof buildIndexData>[0]

const isClient = (env: { readonly name: string } | undefined) => env?.name === "client"

/**
 * The first paint of the map page: the landing (hero render, wordmark, search
 * and intents, from `src/web/shell.ts`) and the app's CSS, inlined, so the
 * page is complete before any script arrives. The wordmark's font is a subset
 * of its few glyphs, inlined too: no request, no reflow. The same plugin emits
 * what makes the app instant and installable: the responsive hero, the
 * precomputed intent answers, the instant-search index, the service worker and
 * the Early Hints for the Worker.
 */
const firstPaint = (): Plugin => ({
  name: "leonida-first-paint",
  buildStart() {
    if (!isClient(this.environment)) return
    for (const [key, { widths }] of Object.entries(HERO)) {
      for (const w of widths) {
        for (const ext of ["avif", "webp"]) this.emitFile({ type: "asset", name: `hero-${key}-${w}.${ext}`, source: read(`./src/web/hero/${key}-${w}.${ext}`) })
      }
    }
    // The landing's answers, rendered by `bun run data:sql`; without them the app asks the API.
    for (const intent of INTENTS) {
      const path = new URL(`./public${INTENT_BUNDLE_DIR}/${intent.id}.json`, import.meta.url)
      if (existsSync(path)) this.emitFile({ type: "asset", name: `intent-${intent.id}.json`, source: readFileSync(path) })
    }
    this.emitFile({ type: "asset", name: "search.json", source: JSON.stringify(buildIndexData(atlasJson())) })
  },
  transformIndexHtml: {
    order: "post",
    handler(html, ctx) {
      // Only the map page: /3d/ and the lab pages have their own first paint.
      if (ctx.path !== "/index.html" && ctx.path !== "/") return html
      const bundle = ctx.bundle ?? {}
      const built = (name: string) => builtAsset(bundle, name)
      const heroSet = (key: HeroKey): HeroSet => {
        const { widths, height } = HERO[key]
        const at = (w: number, ext: string) => built(`hero-${key}-${w}.${ext}`) ?? `/src/web/hero/${key}-${w}.${ext}`
        const set = (ext: string) => widths.map((w) => `${at(w, ext)} ${w}w`).join(", ")
        const largest = widths[widths.length - 1]!
        return { avif: set("avif"), webp: set("webp"), src: at(largest, "webp"), width: largest, height: height(largest) }
      }
      const hero = { tall: heroSet("tall"), wide: heroSet("wide") }
      const intents = Object.fromEntries(INTENTS.flatMap((t) => {
        const url = built(`intent-${t.id}.json`)
        return url ? [[t.id, url]] : []
      }))
      const figures = Object.fromEntries(INTENTS.flatMap((t) => {
        const path = new URL(`./public${INTENT_BUNDLE_DIR}/${t.id}.json`, import.meta.url)
        const n = intentFigure(t.id, existsSync(path) ? JSON.parse(readFileSync(path, "utf8")) : null)
        return n === undefined ? [] : [[t.id, n]]
      }))
      const searchIndex = built("search.json")
      const font = read("./src/web/hero/wm.woff2").toString("base64")
      const wide = `(min-width: ${DESKTOP_MIN_WIDTH}px)`
      const narrow = `(max-width: ${DESKTOP_MIN_WIDTH - 1}px)`
      // A blurred hint of the render paints with the page; the picture replaces it.
      const placeholder = `.landing .hero{background:#2a1b2e url(${placeholders.tall}) 50% 0/cover no-repeat}` +
        `@media ${wide}{.landing .hero{background-image:url(${placeholders.wide});background-position:50% 40%}}`
      let out = html
        .replace(
          "</head>",
          deepLinkScript() +
            `<style>@font-face{font-family:"Atlas Wordmark";src:url(data:font/woff2;base64,${font}) format("woff2");font-display:block}${shellCss()}${placeholder}</style>` +
            `<noscript><style>#shell,#landing{display:none}#about{visibility:visible!important}</style></noscript>` +
            `<link rel="preload" as="image" type="image/avif" imagesrcset="${hero.tall.avif}" imagesizes="100vw" media="${narrow}" fetchpriority="high" />` +
            `<link rel="preload" as="image" type="image/avif" imagesrcset="${hero.wide.avif}" imagesizes="100vw" media="${wide}" fetchpriority="high" />` +
            `<link rel="preload" href="/api/catalog" as="fetch" crossorigin="anonymous" />` +
            `<link rel="preload" href="/world/${world.lo.file}" as="fetch" crossorigin="anonymous" fetchpriority="low" />` +
            splashLinks() +
            `</head>`
        )
        .replace(/<body([^>]*)>/, `<body$1>${landingHtml({ hero, intents, figures, ...(searchIndex ? { searchIndex } : {}) })}${shellHtml()}`)
      // A favicon without a request, unless the page brings its own.
      if (!/rel="icon"/.test(out)) {
        out = out.replace("</head>", `<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(markSvg(64, { radius: 14, inset: 0.16, glow: false }))}" /></head>`)
      }
      // The app is imported after the first paint; fetch it now.
      const links = mainGraph(bundle, false).map((f) => `<link rel="modulepreload" crossorigin href="/${f}">`)
      out = out.replace("</head>", `${links.join("")}</head>`)
      // Inline the app stylesheet: one fewer render-blocking request.
      for (const chunk of Object.values(bundle)) {
        if (chunk.type !== "asset" || !chunk.fileName.endsWith(".css")) continue
        const tag = new RegExp(`<link rel="stylesheet"[^>]*href="/${chunk.fileName}"[^>]*>`)
        out = out.replace(tag, () => `<style>${String(chunk.source)}</style>`)
      }
      return out
    }
  },
  generateBundle: {
    order: "post",
    handler(_options, bundle) {
      if (!isClient(this.environment)) return
      const page = bundle["index.html"]
      if (!page || page.type !== "asset") return
      const scripts = mainGraph(bundle, true).map((f) => `/${f}`)
      const assets = [...HERO_OFFLINE, ...INTENTS.map((t) => `intent-${t.id}.json`), "search.json"].flatMap((name) => builtAsset(bundle, name) ?? [])
      const shell = [
        "/",
        ...scripts,
        ...assets,
        "/manifest.webmanifest",
        "/icons/icon-192.png",
        "/icons/apple-touch-icon.png"
      ]
      const packs = [world.lo.file, world.ids.file, world.hi.file].map((f) => `/world/${f}`)
      const version = createHash("sha256").update(JSON.stringify(shell)).update(String(page.source)).digest("hex").slice(0, 12)
      this.emitFile({ type: "asset", fileName: "sw.js", source: serviceWorkerSource({ version, shell, world: packs, warm: packs }) })
      // Early Hints: the Worker sends these as Link headers on the home page, and Cloudflare replays them as a 103.
      const hints = scripts.slice(0, 8).map((f) => `<${f}>; rel=preload; as=script; crossorigin=anonymous`)
      this.emitFile({ type: "asset", fileName: "hints.json", source: JSON.stringify({ version, link: hints.join(", ") }) })
    }
  }
})

/** The built URL of an asset emitted as `name` (`hero-tall-780.avif` becomes `/assets/hero-tall-780-<hash>.avif`). */
const builtAsset = (bundle: Rolldown.OutputBundle, name: string) => {
  const dot = name.lastIndexOf(".")
  const [stem, ext] = [name.slice(0, dot), name.slice(dot)]
  const asset = Object.values(bundle).find((c) => c.type === "asset" && c.fileName.startsWith(`assets/${stem}-`) && c.fileName.endsWith(ext))
  return asset ? `/${asset.fileName}` : undefined
}

/**
 * The map page's scripts: the entry, everything it imports, and (for the
 * service worker) everything it imports later. Ordered entry first.
 */
const mainGraph = (bundle: Rolldown.OutputBundle, dynamic: boolean): Array<string> => {
  const seen = new Set<string>()
  const walk = (fileName: string) => {
    const chunk = bundle[fileName]
    if (!chunk || chunk.type !== "chunk" || seen.has(fileName)) return
    seen.add(fileName)
    for (const dep of chunk.imports) walk(dep)
    if (dynamic) for (const dep of chunk.dynamicImports) walk(dep)
  }
  const entry = Object.values(bundle).find((c) => c.type === "chunk" && c.isEntry && c.name === "main")
  const boot = Object.values(bundle).find((c) => c.type === "chunk" && c.facadeModuleId?.endsWith("/src/web/boot.ts"))
  if (dynamic && entry) walk(entry.fileName)
  if (boot) walk(boot.fileName)
  return [...seen]
}

export default defineConfig({
  plugins: [tailwindcss(), firstPaint()],
  // Page entries belong to the browser build only: Alchemy's Cloudflare build also
  // bundles the Worker, and a top-level input would become a Worker entry too.
  environments: {
    client: {
      build: {
        rolldownOptions: {
          input: { main: "index.html", constellation: "lab/flamingo-sky/index.html", world3d: "3d/index.html", drift: "lab/drift/index.html", embed: "embed/index.html" }
        }
      }
    }
  },
  // Local preview caches like production (public/_headers), so preloads are reused.
  preview: { headers: { "cache-control": "public, max-age=3600" } },
  server: { proxy: { "/api": "http://localhost:8791", "/mcp": "http://localhost:8791", "/llms.txt": "http://localhost:8791" } }
})
