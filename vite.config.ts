import tailwindcss from "@tailwindcss/vite"
import { readFileSync } from "node:fs"
import { defineConfig, type Plugin } from "vite"
import { deepLinkScript, landingHtml, shellCss, shellHtml } from "./src/web/shell.ts"
import world from "./src/web/world.json" with { type: "json" }

const read = (path: string) => readFileSync(new URL(path, import.meta.url))

/** The hero renders (our own 3D world at golden hour), emitted as hashed assets. */
const HERO = { tall: "./src/web/hero/tall.webp", wide: "./src/web/hero/wide.webp" } as const
type HeroKey = keyof typeof HERO

/**
 * The first paint of the map page: the landing (hero render, wordmark, search
 * and intents, from `src/web/shell.ts`) and the app's CSS, inlined, so the
 * page is complete before any script arrives. The wordmark's font is a subset
 * of its few glyphs, inlined too: no request, no reflow.
 */
const firstPaint = (): Plugin => ({
  name: "leonida-first-paint",
  buildStart() {
    if (this.environment?.name !== "client") return
    for (const [key, path] of Object.entries(HERO)) {
      this.emitFile({ type: "asset", name: `hero-${key}.webp`, source: read(path) })
    }
  },
  transformIndexHtml: {
    order: "post",
    handler(html, ctx) {
      // Only the map page: /3d/ and the lab pages have their own first paint.
      if (ctx.path !== "/index.html" && ctx.path !== "/") return html
      const bundle = ctx.bundle ?? {}
      const built = (key: HeroKey) => {
        const asset = Object.values(bundle).find((c) => c.type === "asset" && c.fileName.startsWith(`assets/hero-${key}-`))
        return asset ? `/${asset.fileName}` : HERO[key].slice(1)
      }
      const hero = { tall: built("tall"), wide: built("wide") }
      const font = read("./src/web/hero/wm.woff2").toString("base64")
      let out = html
        .replace(
          "</head>",
          deepLinkScript() +
            `<style>@font-face{font-family:"Atlas Wordmark";src:url(data:font/woff2;base64,${font}) format("woff2");font-display:block}${shellCss()}</style>` +
            `<noscript><style>#shell,#landing{display:none}#about{visibility:visible!important}</style></noscript>` +
            `<link rel="preload" as="image" href="${hero.tall}" media="(max-width: 639px)" fetchpriority="high" />` +
            `<link rel="preload" as="image" href="${hero.wide}" media="(min-width: 640px)" fetchpriority="high" />` +
            `<link rel="preload" href="/api/catalog" as="fetch" crossorigin="anonymous" />` +
            `<link rel="preload" href="/world/${world.lo.file}" as="fetch" crossorigin="anonymous" fetchpriority="low" /></head>`
        )
        .replace(/<body([^>]*)>/, `<body$1>${landingHtml(hero)}${shellHtml()}`)
      // A favicon without a request, unless the page brings its own.
      if (!/rel="icon"/.test(out)) {
        const icon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0b1220"/><path d="M16 5l11 11-11 11L5 16z" fill="#ff5a9e"/></svg>`
        out = out.replace("</head>", `<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(icon)}" /></head>`)
      }
      // The app is imported after the first paint; fetch it now.
      const boot = Object.values(bundle).find((c) => c.type === "chunk" && c.facadeModuleId?.endsWith("/src/web/boot.ts"))
      const preload = new Set<string>()
      const walk = (fileName: string) => {
        const chunk = bundle[fileName]
        if (!chunk || chunk.type !== "chunk" || preload.has(fileName)) return
        preload.add(fileName)
        for (const dep of chunk.imports) walk(dep)
      }
      if (boot) walk(boot.fileName)
      const links = [...preload].map((f) => `<link rel="modulepreload" crossorigin href="/${f}">`)
      out = out.replace("</head>", `${links.join("")}</head>`)
      // Inline the app stylesheet: one fewer render-blocking request.
      for (const chunk of Object.values(bundle)) {
        if (chunk.type !== "asset" || !chunk.fileName.endsWith(".css")) continue
        const tag = new RegExp(`<link rel="stylesheet"[^>]*href="/${chunk.fileName}"[^>]*>`)
        out = out.replace(tag, () => `<style>${String(chunk.source)}</style>`)
      }
      return out
    }
  }
})

export default defineConfig({
  plugins: [tailwindcss(), firstPaint()],
  // Page entries belong to the browser build only: Alchemy's Cloudflare build also
  // bundles the Worker, and a top-level input would become a Worker entry too.
  environments: {
    client: {
      build: {
        rolldownOptions: {
          input: { main: "index.html", constellation: "lab/flamingo-sky/index.html", world3d: "3d/index.html", drift: "lab/drift/index.html" }
        }
      }
    }
  },
  // Local preview caches like production (public/_headers), so preloads are reused.
  preview: { headers: { "cache-control": "public, max-age=3600" } },
  server: { proxy: { "/api": "http://localhost:8791", "/mcp": "http://localhost:8791", "/llms.txt": "http://localhost:8791" } }
})
