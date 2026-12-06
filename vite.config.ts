import tailwindcss from "@tailwindcss/vite"
import { readFileSync } from "node:fs"
import { defineConfig, type Plugin } from "vite"
import { CHIPS, preloadScript, shellCss, shellHtml } from "./src/web/shell.ts"
import tiles from "./src/web/tiles.json"

/**
 * The first paint: the island drawn from our own basemap (`src/web/shell.svg`)
 * and the app's CSS, inlined in the page, so the map is on screen before any
 * script or stylesheet arrives. The live map fades it out once it has drawn.
 */
const firstPaint = (): Plugin => ({
  name: "leonida-first-paint",
  transformIndexHtml: {
    order: "post",
    handler(html, ctx) {
      const svg = readFileSync(new URL("./src/web/shell.svg", import.meta.url), "utf8")
      let out = html
        .replace(
          "</head>",
          `<style>${shellCss()}</style><noscript><style>#shell{display:none}</style></noscript><link rel="preload" href="/api/catalog" as="fetch" crossorigin="anonymous" />` +
            `<script>${preloadScript(tiles.version, "Open Sans Semibold")}</script></head>`
        )
        .replace(/<body([^>]*)>/, `<body$1>${shellHtml(svg, CHIPS[0]!.label, CHIPS.slice(0, 6).map((c) => c.label))}`)
      // A favicon without a request, unless the page brings its own.
      if (!/rel="icon"/.test(out)) {
        const icon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a1822"/><path d="M16 5l11 11-11 11L5 16z" fill="#ec4899"/></svg>`
        out = out.replace("</head>", `<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(icon)}" /></head>`)
      }
      const bundle = ctx.bundle ?? {}
      // The app is imported after the first paint; fetch it, MapLibre and the MapLibre worker now.
      const boot = Object.values(bundle).find((c) => c.type === "chunk" && c.facadeModuleId?.endsWith("/src/web/boot.ts"))
      const preload = new Set<string>()
      const walk = (fileName: string) => {
        const chunk = bundle[fileName]
        if (!chunk || chunk.type !== "chunk" || preload.has(fileName)) return
        preload.add(fileName)
        for (const dep of chunk.imports) walk(dep)
      }
      if (boot) walk(boot.fileName)
      const worker = Object.values(bundle).find((c) => c.type === "asset" && c.fileName.includes("maplibre-gl-worker"))
      const links = [...preload].map((f) => `<link rel="modulepreload" crossorigin href="/${f}">`)
      if (worker) links.push(`<link rel="preload" as="fetch" crossorigin="anonymous" href="/${worker.fileName}">`)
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
          input: { main: "index.html", constellation: "lab/flamingo-sky/index.html" },
          output: {
            // MapLibre changes rarely: its own chunk stays cached across app deploys and downloads in parallel.
            codeSplitting: { groups: [{ name: "maplibre", test: /node_modules[\\/]maplibre-gl/ }] }
          }
        }
      }
    }
  },
  // Local preview caches like production (public/_headers), so preloads are reused.
  preview: { headers: { "cache-control": "public, max-age=3600" } },
  server: { proxy: { "/api": "http://localhost:8791", "/mcp": "http://localhost:8791", "/llms.txt": "http://localhost:8791" } }
})
