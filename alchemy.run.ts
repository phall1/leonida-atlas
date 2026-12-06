/**
 * Leonida Atlas on Cloudflare: one Worker serving the map app (static
 * assets), and one `AtlasStore` Durable Object holding every place in its
 * SQLite storage and serving the HTTP API and the MCP server.
 *
 * Updating the data is a deploy: `bun run data:build && bun run deploy`. The
 * deploy ships `public/data/atlas.sql.gz` and its version; the Durable Object
 * imports it on its next start when the version differs.
 */
import * as Alchemy from "alchemy"
import * as Cloudflare from "@alchemy.run/cloudflare"
import * as RemovalPolicy from "alchemy/RemovalPolicy"
import * as Effect from "effect/Effect"

export default Alchemy.Stack(
  "leonida-atlas",
  {
    providers: Cloudflare.providers(),
    // ALCHEMY_STATE=cloudflare keeps state in the account's Cloudflare state store, which CI
    // and every machine share. Without it, state is local in .alchemy/ (see AGENTS.md).
    state: process.env.ALCHEMY_STATE === "cloudflare" ? Cloudflare.state() : Alchemy.localState()
  },
  Effect.gen(function*() {
    const isProd = (yield* Alchemy.Stage) === "prod"

    const site = yield* Cloudflare.Website.EffectUI("Website", {
      ...(isProd ? { name: "leonida-atlas", domain: "gta.phall.io" } : {}),
      main: "src/worker.ts",
      compatibility: { date: "2026-12-01" },
      env: { ATLAS: Cloudflare.DurableObject("AtlasStore") },
      // The Worker sees every request: it adds discovery headers, negotiates Markdown,
      // and sends anything that is not a static file to the store's pages (real 404s, no SPA fallback).
      assets: { runWorkerFirst: true, notFoundHandling: "none" },
      observability: { enabled: true }
    }).pipe(RemovalPolicy.retain(isProd))

    return { url: site.url }
  })
)
