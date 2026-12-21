# atlas-site

Prerenders everything the old Worker and Durable Object generated on request for people, crawlers and agents, as static files the host serves for free.

```sh
cargo gc run --release -p atlas-site -- --data data --out dist
```

Flags: `--server-json FILE` (default `server.json` beside the data directory) and `--places none|all` (default `none`, see below). The build takes about 3 s and writes about 4,600 files (74 MB, 46 MB of which are downloads). The output is deterministic. Write into a clean `dist/`: the generator overwrites its own files but does not delete stale ones. The app lane owns `dist/index.html`.

## What it writes

| Path | Source |
|---|---|
| `<type>.html`, `<type>.md`, `<type>/<key>.html`, `<type>/<key>.md` | Every entity and type index (`Pages.ts`) |
| `types.*`, `categories.*`, `categories/<id>.*` | Coverage and place categories |
| `index.md` | The home Markdown: front matter plus llms.txt |
| `llms.txt`, `llms-full.txt`, `robots.txt`, `sitemap.xml`, `sitemaps/*.xml` | `Discovery.ts`, `Site.ts` |
| `openapi.json`, `api/openapi.json`, `api/docs.{html,md}` | `assets/openapi.json` |
| `.well-known/{api-catalog, mcp.json, mcp/server-card.json, agent-card.json, ai-catalog.json, agent-skills/...}` | `Discovery.ts` |
| `downloads/` | `scripts/emit-downloads.ts` |
| `server.json` | Copied from the repo root |
| `_headers`, `_redirects` | `src/host.rs` |

Pages are written as `foo.html`, not `foo/index.html`. Cloudflare's default `html_handling` (`auto-trailing-slash`) serves `/foo` from `foo.html` with no redirect, so canonical URLs stay without a trailing slash.

Markdown: static assets cannot negotiate on `Accept`, so each page's Markdown is at `<canonical>.md`. The HTML links it with `<link rel="alternate" type="text/markdown">`, and `_headers` adds a `Link` header to both representations. See `src/host.rs` for how the rules avoid a placeholder matching the `.md` twin.

## Place pages

There are 30,093 places, so a page per place would be 60,186 files. That is three times Cloudflare's free-plan limit of 20,000 files per deploy. By default no place page is prerendered. The sitemaps still list every place URL. The Worker renders a place page when no static file matches, by calling the library:

```rust
atlas_site::page(&atlas, "/places/gtadb:L12")      // Some(Page { html, markdown })
atlas_site::page(&atlas, "/places/gtadb:L12.md")   // the same page
```

The library does no I/O and builds for `wasm32-unknown-unknown`. `--places all` prerenders them anyway (64,777 files, 275 MB), for hosts without that limit.

## Left to the Worker

These need a request or a query, so no static file can answer them: `/places/*` (above), `/a2a` (GET card and POST JSON-RPC), `/.well-known/search?q=`, `/api/health` and the rest of `/api/*` and `/mcp`.

`/api/docs` and `/api/openapi.json` are static files under `/api/`. Exclude them from `run_worker_first`, for example `["/api/*", "!/api/docs", "!/api/openapi.json", "/mcp*"]`, or have the Worker pass them to `env.ASSETS`.

For `/places/*` to reach the Worker, `not_found_handling` must not be `single-page-application`.

## OpenAPI

`assets/openapi.json` is the document the TypeScript server generated (`OpenApi.fromApi(LeonidaApi)`). atlas-core does not describe its routes, so this file is now the source. Edit it when `/api` grows. `tests/site.rs` fails if a published operation has no test input or the engine does not answer it. `/api/docs` is a static page listing every operation and its parameters, in place of the Scalar app.

## Tests

```sh
cargo gc test -p atlas-site
cargo gc clippy -p atlas-site --all-targets -- -D warnings
```

The tests run the generator on the real `data/` and check that:

- every sitemap URL and every site link resolves to a file (or to a Worker route);
- every HTML page has its Markdown twin;
- the discovery documents keep their shape: server card tools, skill digest, ai-catalog links, llms.txt sections;
- the output stays under the file and `_headers` limits;
- the build is deterministic.

These come from `test/agent-readiness.test.ts` and the document-level part of `test/openapi-contract.test.ts`.

`tests/golden/` holds pages and documents recorded from the TypeScript server for the data whose SHA-256 is in `DATA_SHA256`, including two place pages and a category. Output must match them byte for byte. When the data changes, that test skips itself.

## Differences from the TypeScript server

- **Category pages are not paginated.** A static host ignores `?page=N`, so one page lists every place. It is identical to the old page 1 for the 240 categories with 500 places or fewer. The 9 larger ones are complete lists, and the largest is 0.6 MB of HTML.
- **The downloads version** is the first 16 hex digits of the SHA-256 of `atlas.json`, because the old one hashed the SQL dump. The four data files are byte-identical to the old downloads.
- **No `x-markdown-tokens` or `Vary: Accept`.** `Accept: text/markdown` on a canonical URL returns HTML; use `.md`.
- **`/api/docs` is a static reference**, not the interactive Scalar app.
- **The page CSS keeps the old colour literals.** atlas-theme pulls in Rune, which a build tool and the Worker should not carry.
