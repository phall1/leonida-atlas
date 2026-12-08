import tailwindcss from "@tailwindcss/vite"
import { createHash } from "node:crypto"
import { existsSync, readFileSync } from "node:fs"
import { defineConfig, type Plugin, type Rolldown } from "vite"
import { themeBootScript, themeCss, themesScript } from "./src/theme/css.ts"
import { loadThemes } from "./src/theme/load.ts"
import { markSvg, splashLinks } from "./src/web/brand.ts"
import { buildIndexData } from "./src/web/Find.ts"
import { INTENT_BUNDLE_DIR } from "./src/web/IntentData.ts"
import { serviceWorkerSource } from "./src/web/serviceWorker.ts"
import { assetsScript, INTENTS, shellCss, shellHtml } from "./src/web/shell.ts"
import world from "./src/web/world.json" with { type: "json" }

const read = (path: string) => readFileSync(new URL(path, import.meta.url))

const atlasJson = () => JSON.parse(read("./data/atlas.json").toString("utf8")) as Parameters<typeof buildIndexData>[0]

const isClient = (env: { readonly name: string } | undefined) => env?.name === "client"

/**
 * The themes (src/theme/themes/*.json), validated against the theme schema:
 * an invalid theme stops the build. Read per page, so a theme file edited
 * under `vite dev` shows on reload.
 */
const themeHead = () => {
  const themes = loadThemes()
  return { css: themeCss(themes), boot: themeBootScript(themes), data: themesScript(themes) }
}

/**
 * The first paint of the map page: the island and the panel (`src/web/shell.ts`
 * and `src/web/shell.svg`) and the app's CSS, inlined, so the map is on screen
 * before any script arrives. The same plugin emits what makes the app instant
 * and installable: the precomputed intent answers, the instant-search index,
 * the service worker and the Early Hints for the Worker.
 */
const firstPaint = (): Plugin => ({
  name: "leonida-first-paint",
  buildStart() {
    if (!isClient(this.environment)) return
    // The suggestions' answers, rendered by `bun run data:sql`; without them the app asks the API.
    for (const intent of INTENTS) {
      const path = new URL(`./public${INTENT_BUNDLE_DIR}/${intent.id}.json`, import.meta.url)
      if (existsSync(path)) this.emitFile({ type: "asset", name: `intent-${intent.id}.json`, source: readFileSync(path) })
    }
    this.emitFile({ type: "asset", name: "search.json", source: JSON.stringify(buildIndexData(atlasJson())) })
  },
  transformIndexHtml: {
    order: "post",
    handler(html, ctx) {
      // The map-only page for the iOS app: the themes, and the theme picked before it paints (`?theme=`).
      if (ctx.path === "/embed/index.html") {
        const theme = themeHead()
        return html.replace("</head>", `<style>${theme.css}</style>${theme.boot}${theme.data}</head>`)
      }
      // The 3D world: the default theme's tokens (night: the world is drawn at its own time of day, not in the page's theme) and the mark.
      if (ctx.path === "/3d/index.html" || ctx.path === "/3d/") {
        const icon = `<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(markSvg(64, { radius: 14, inset: 0.16, glow: false }))}" />`
        return html.replace("</head>", `<style>${themeHead().css}</style>${icon}</head>`)
      }
      // Only the map page: /3d/ and the lab pages have their own first paint.
      if (ctx.path !== "/index.html" && ctx.path !== "/") return html
      const bundle = ctx.bundle ?? {}
      const built = (name: string) => builtAsset(bundle, name)
      const intents = Object.fromEntries(INTENTS.flatMap((t) => {
        const url = built(`intent-${t.id}.json`)
        return url ? [[t.id, url]] : []
      }))
      const searchIndex = built("search.json")
      const svg = read("./src/web/shell.svg").toString("utf8")
      const theme = themeHead()
      let out = html
        .replace(
          "</head>",
          // Every theme's tokens, then the script that picks one before the first paint, then the island in it.
          `<style>${theme.css}${shellCss()}</style>` +
            theme.boot +
            theme.data +
            `<noscript><style>#shell{display:none}#about{visibility:visible!important}</style></noscript>` +
            `<link rel="preload" href="/api/catalog" as="fetch" crossorigin="anonymous" />` +
            `<link rel="preload" href="/world/${world.lo.file}" as="fetch" crossorigin="anonymous" fetchpriority="low" />` +
            splashLinks() +
            `</head>`
        )
        .replace(/<body([^>]*)>/, `<body$1>${shellHtml(svg)}${assetsScript({ intents, ...(searchIndex ? { searchIndex } : {}) })}`)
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
      const assets = [...INTENTS.map((t) => `intent-${t.id}.json`), "search.json"].flatMap((name) => builtAsset(bundle, name) ?? [])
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

/** The built URL of an asset emitted as `name` (`search.json` becomes `/assets/search-<hash>.json`). */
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
