# atlas-worker

The Leonida Atlas Cloudflare Worker (workers-rs). It is stateless and answers only what no static file can:

| Path | Answer |
|---|---|
| `/api/*`, `/api/v1/*` | `atlas_core::api::handle`, byte for byte (`Response::body_text`). `/api/health` needs no data. Any other `/api` path is passed to the static assets, then a JSON 404. `/api/docs`, `/api/openapi.json` and `/api/layers/<id>/features` (prerendered by atlas-site) are static files the Worker does not run for. |
| `/mcp` | MCP Streamable HTTP, one JSON response per POST. `2026-07-28` (stateless: `server/discover`, `tools/list`, `tools/call`) and `2025-11-25`, `2025-06-18`, `2025-03-26` (`initialize`, `ping`, `tools/list`, `tools/call`). GET and DELETE get 405. |
| `/places/<id>`, `/places/<id>.md` | `atlas_site::page` (HTML, or Markdown for `.md` or `Accept: text/markdown`) |
| `/a2a` | GET: the agent card. POST: A2A `message/send` and `SendMessage` (deterministic search) |
| `/.well-known/search?q=` | Markdown search results for agents |

Everything else is a static file served by Cloudflare without running the Worker. A write (`POST`, `PUT`, ...) to any other path gets 405.

Only POSTs to `/mcp`, `/a2a`, `/api/plan` and `/api/plan/tour` read the body (`route::reads_body`), so other requests can still be passed to the assets. Bodies over 64 KB get 413 before parsing. Text inputs are capped by atlas-core (200 characters, 8 words for `q` and `goal`), so no request's matching cost grows with its input.

Every reply has open CORS, and `OPTIONS` is the preflight. GET answers carry a weak ETag made from the bundle's sha256 (`atlas-version.json`), the code revision and the Markdown variant. `If-None-Match` gets a 304 before the bundle is decoded; `If-None-Match: *` never does, since that check runs before anyone knows the resource exists. Answers are also kept in the colo's Cache API for a day under that tag, so a new deploy never serves an old answer. Clients get `Cache-Control: public, max-age=300`.

The decision logic is pure functions over a plain request (`http`, `api`, `mcp`, `site`, `route`), so it is tested natively. `entry.rs` (wasm only) does the I/O. Only these routes decode the bundle: engine routes under `/api`, MCP `tools/call`, place pages, `/.well-known/search` and A2A POST. Health, MCP discovery and listing, the A2A card and revalidations never do.

## Build and run

```sh
cargo install worker-build --version 0.9.0 --locked
cargo gc run --release -p atlas-core --bin bundle -- --data data --out dist/data   # dist/data/atlas.bin
cargo gc run --release -p atlas-site -- --data data --out dist
# Recommended for the free plan: the bundle is compiled in and decoded at isolate startup.
ATLAS_BUNDLE_DIR=$PWD/dist/data CARGO_PROFILE_RELEASE_OPT_LEVEL=s ATLAS_WORKER_REVISION=$(crates/atlas-worker/revision.sh) \
  worker-build --release crates/atlas-worker --features embedded
bunx wrangler dev --port 8850          # any free port except 8787 and 8791
crates/atlas-worker/smoke.sh http://127.0.0.1:8850
```

Without `--features embedded`, the Worker fetches `/data/atlas.bin` from `ASSETS` and decodes it on the first request in each isolate that needs it.

`CARGO_PROFILE_RELEASE_OPT_LEVEL=s` matters: with the workspace's `opt-level = "z"` the decode is about 1.7 times slower (82 ms against 49 ms in V8). `ATLAS_WORKER_REVISION` goes into the ETag, so a code-only deploy also invalidates cached answers. `revision.sh` gives `git describe --always --dirty` plus a hash of every source the Worker compiles (atlas-core, atlas-site, atlas-worker, `Cargo.lock`), tracked or not, so a deploy from an uncommitted tree gets its own ETags. Without it, the crate version is used.

## wrangler.jsonc

```jsonc
{
  "name": "leonida-atlas",
  "main": "crates/atlas-worker/build/index.js",
  "compatibility_date": "2026-12-01",
  "build": {
    "command": "ATLAS_BUNDLE_DIR=$PWD/dist/data CARGO_PROFILE_RELEASE_OPT_LEVEL=s ATLAS_WORKER_REVISION=$(crates/atlas-worker/revision.sh) worker-build --release crates/atlas-worker --features embedded"
  },
  "assets": {
    "directory": "dist",
    "binding": "ASSETS",
    "run_worker_first": ["/api/*", "!/api/docs", "!/api/docs.md", "!/api/openapi.json", "!/api/layers/*", "!/api/v1/layers/*", "/mcp", "/mcp/*", "/places/*", "/a2a", "/.well-known/search", "/app/*.wasm", "/data/*.bin"]
    // not_found_handling: leave it unset ("none"), or "404-page" once dist has a 404.html.
    // Never "single-page-application": /places/* must reach the Worker.
  },
  "routes": [{ "pattern": "gta.phall.io", "custom_domain": true }],
  "observability": { "enabled": true }
}
```

A static path under `/api` must be excluded with `!`, or the Worker answers it and the `_headers` rules never apply (`atlas-site/tests/site.rs` checks the list). `!` patterns take precedence over the positive ones, and order does not matter ([Cloudflare docs](https://developers.cloudflare.com/workers/static-assets/binding/#run_worker_first)). `/api/*` does not match a bare `/api`. A path that matches no pattern can still invoke the Worker when no file matches and `not_found_handling` is `"none"`. The Worker then passes it to `ASSETS`, which returns the 404. `dist/data/atlas.bin` must exist before the Worker is built when `embedded` is on.

`/app/*.wasm` and `/data/*.bin` come to the Worker so it can serve their brotli-11 twins (`<path>.br`, written by `atlas-shell`) as they are, with `Content-Encoding: br` and `encodeBody: "manual"`: the edge compresses on the fly at about quality 4, which leaves 25–30% on the table for these files (the wasm is 4.1 MB at quality 11). A client without brotli, or a file without a twin, gets the asset. The Worker sets the headers itself (`_headers` does not apply to its answers): immutable for content-hashed names. The deploy's live smoke test checks that both arrive as brotli and decode to the real files.

## Tests

```sh
cargo gc test -p atlas-worker
cargo gc clippy -p atlas-worker --all-targets -- -D warnings
cargo gc clippy -p atlas-worker --all-targets --target wasm32-unknown-unknown -- -D warnings
```

The unit tests cover routing, CORS, query decoding, ETag and 304, Markdown errors, and the MCP envelopes: transport checks, `2026-07-28` header and metadata rules, sessions, tool lists and results per revision. They also cover A2A and agent search errors. `smoke.sh` runs the end to end checks against a running Worker.

71 requests recorded from the TypeScript server (MCP in every revision, A2A, agent search, place pages, API errors) were replayed against `wrangler dev`. 33 matched byte for byte and 34 after normalising the differences below. The other 4 are validation wording from atlas-core (3) and the Markdown 404 (1).

## Differences from the TypeScript server

- **MCP sessions are stateless.** The session id is `<version>.<uuid>`, and any well-formed id is accepted, so a client that lands on another isolate keeps working. The TS server answered 404 there. An id this server could not have issued still gets 404.
- **MCP capabilities** advertise only `tools` with `listChanged: false`. The TS server also advertised `logging` and `completions`, and `listChanged: true`, though nothing changes. `logging/setLevel` is now "method not found".
- **No `website.effect/toolError` `_meta`, and no `_tag` inside JSON-RPC errors.** Both were Effect internals.
- **MCP accepts any `Origin`.** The TS server rejected every request with an `Origin` header (403), so browser agents could not connect despite open CORS.
- **API errors in Markdown.** With `Accept: text/markdown`, a 4xx or 5xx `/api` body is Markdown. Answers stay JSON.
- **Bad-argument wording** comes from atlas-core, not Effect Schema. The shape is the same.

## Cost

Measured locally: workerd under `wrangler dev`, V8 CPU profiles through the inspector at 50 µs sampling (which adds overhead), and a Node harness for decode alone. Cloudflare's CPUs differ.

| | CPU |
|---|---|
| Bundle decode (`Atlas::from_bytes`, opt-level s, V8) | 45 to 55 ms first time in an isolate (28 ms when warm) |
| Cold request without `embedded` (asset fetch, copy into wasm, decode, GC) | 108 ms (127 ms at opt-level z) |
| Cold request with `embedded` (decode already done at startup) | 10 ms, mostly first-call wasm compilation |
| Health, MCP `tools/list`, A2A card, 304, Cache API hit | 0.2 to 2 ms |
| Warm: entity, types, overview, search, `tools/call` | 1 to 5 ms |
| Warm: place page, `/.well-known/search` | 3 to 6 ms |
| Warm: route | 4 to 7 ms |
| Warm: plan | 7 to 12 ms (3 ms natively) |
| `layers/*/features` | static files since atlas-site prerenders them (the vehicles layer is 3 MB: 36 ms and +28 MB in the Worker) |

Memory: about 60 MB of wasm linear memory once decoded, in either mode. Without `embedded`, add a transient 12.5 MB `ArrayBuffer`. With `embedded`, the 12.5 MB bundle stays in linear memory for the isolate's life: `include_bytes!` places it in an active data segment, which wasm copies into linear memory at instantiation, and linear memory never shrinks, so it cannot be released after decoding. Releasing it would need the bundle outside linear memory, e.g. a passive segment dropped with `data.drop` (not expressible from stable Rust) or a separate `Data` module copied in and dropped (which brings back the copy cost). Measured peak: 80 MB decoded, and a 3 MB layer answer added 28 MB, which is why layer features are now static files. Answers are no longer copied for the colo cache: the cached copy is a JS clone of the response.

## Size

Cloudflare limits only the **uncompressed** Worker, to 64 MiB on every plan. The compressed limits (3 MB free, 10 MB paid) were removed on 2026-09-04 ([changelog](https://developers.cloudflare.com/changelog/post/2026-09-04-increased-worker-size-limit/), [limits](https://developers.cloudflare.com/workers/platform/limits/#worker-size)). `just deploy` builds with a dry run, then `size-check.sh` fails over 60 MiB uncompressed (`ATLAS_WORKER_MAX_BYTES` overrides it) and prints the gzip size for reference. Script size: 1.34 MB (0.50 MB gzip) without the bundle, and 13.9 MB (2.78 MB gzip) with `embedded`. Size still costs startup: the global scope must run within 1 s.

**Free plan verdict.**

- Use the `embedded` build. Global-scope startup is bounded by the 1 s startup limit, not by the 10 ms per-request limit, and standard Workers are not billed for it.
- After that, almost every request stays well under 10 ms. `plan` and large layer feature collections come near it, but they are few, cacheable URLs, and Cloudflare tolerates infrequent overruns per isolate.
- Without `embedded`, every new isolate's first data request takes about 100 ms. That breaks the limit on every cold start, and crawlers spread over many colos make cold starts frequent. Do not run that mode on the free plan.
- The binding constraint is the free plan's **100,000 Worker requests a day**. Static files do not count against it, but `/places/*` does. There are 30,093 place URLs in the sitemap, so one full crawl takes 30% of a day, and crawler and agent traffic together can exhaust it. Requests over the limit fail.
- If traffic grows: Workers Paid ($5 a month for 10 million requests and 30 million CPU-ms) removes both limits. Or prerender place pages on a host without the 20,000-file limit (`atlas-site --places all`).
- Check `startup_time_ms` in the output of the first `wrangler deploy`.

**atlas-core changes that would make the bundle-from-assets mode free-plan safe** (not made here, since atlas-core belongs to another lane):

1. Store the derived lookups in the bundle. `Atlas::from_bundle` (`build_lookup`, `build_place_index`, `Knowledge::new`, `Roads::new`) is about half of the decode: 25 of 49 ms.
2. Use a zero-copy layout (rkyv, or offset tables over one buffer) so that loading is validation plus pointer setup, well under 5 ms. It would also cut memory from about 60 MB to about the bundle's 12.5 MB.
3. Or split the bundle into sections (places plus FTS, entities, roads) that are decoded on first use per route. Places are 6.7 MB, entities 3.7 MB, FTS 1.9 MB and roads 0.8 MB, so an entity or MCP lookup would decode about a third.
