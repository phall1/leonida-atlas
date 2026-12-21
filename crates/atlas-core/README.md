# atlas-core

The Leonida Atlas query engine. It is pure Rust with no I/O and builds for `wasm32-unknown-unknown`. The browser app and the Worker run the same engine on the same bytes. It replaces the TypeScript query layer (`src/domain`, `src/atlas`) and the SQLite store: everything is in memory, and the indexes are built when the bundle is decoded.

Every response serialises to the JSON today's API sends. 482 recorded requests are checked against the TypeScript engine byte for byte (`tests/engine/parity.rs`), including all 330 search requests.

## Bundle

```sh
cargo gc run --release -p atlas-core --bin bundle -- --data data --out dist/data
```

This reads `data/atlas.json` and `data/roads.json` and writes two files:

- `atlas.bin`: the 4-byte magic `ATLS`, then `FORMAT_VERSION` as a little-endian u32, then one postcard-encoded bundle. The bundle holds the dataset, the road graph (CSR, decimetres), the FTS index and the places sorted by id. Building the index happens at bundle time, so decoding is just reading plus cheap lookups. Format 2 codes for brotli on the wire: positions in whole centimetres as zigzag varints (exactly the recorded values; anything finer falls back to raw `f64`), road nodes as coordinate deltas with per-node degrees and edge targets relative to their source, and the FTS postings with delta-coded document numbers and term offsets as list lengths. That is 27% smaller than format 1 at the edge's brotli quality and 14% smaller at quality 11.
- `atlas-version.json`: `{format, dataVersion, builtAt, sha256, bytes, gzipBytes}`. Use `sha256` as the cache key.

Output is deterministic: the same data gives the same bytes. Bump `FORMAT_VERSION` in `src/bundle.rs` whenever any bundled type changes shape. A bundle of another version fails with `BundleError::UnsupportedFormat`.

Current figures (Apple M-series, release profile with opt-level z):

| | |
|---|---|
| `atlas.bin` | 11.7 MB raw, 1.37 MB brotli 11, 1.6 MB brotli 4 |
| `Atlas::from_bytes` | 50 to 60 ms native |
| Peak RSS (decode plus 5 searches) | about 80 MB |
| Release cdylib wasm that uses the whole API, no `wasm-opt` | 924 KB raw, 280 KB gzip |

## API

`Atlas::from_bytes(&[u8])` decodes a bundle. `Atlas::from_data(AtlasData, RoadGraphData)` builds one from the JSON data instead.

Each endpoint takes a typed request: deserialise it from the same JSON the API and MCP accept, then call `validate()`. Each returns a `Serialize` response.

| Endpoint | Call | Notes |
|---|---|---|
| `/overview` | `overview()` | |
| `/catalog` | `catalog()` | |
| `/search` | `search(&SearchParams)` | `total` counts every match |
| `/suggest` | `suggest(&SuggestParams)` | |
| `/nearby` | `nearby(&NearbyParams)` | |
| `/places/:id` | `place(id)` | |
| `/vehicles` | `vehicles(&VehicleParams)` | |
| `/weapons` | `weapons(&WeaponParams)` | |
| `/wildlife` | `wildlife(&SpeciesParams)` | |
| `/area` | `area(&AreaParams)` | |
| `/regions` | `regions(Option<&str>)` | |
| `/route` | `route(&RouteParams)` | |
| `/types` | `types()` | |
| `/entities` | `entities(&EntityQuery)` | `where` takes `=`, `!=`, `>`, `>=`, `<`, `<=`; an unreadable `where` matches nothing and says so in `coverage` |
| `/entities/:id` | `entity(id)` | Accepts an id or a canonical URL |
| `/layers/:layer/features` | `layer_features(layer)` | |
| `/plan` (GET and POST) | `plan(&PlannerParams)` | |
| `/plan/tour` (GET and POST) | `tour(&TourParams)` | `planner::tour::tour_with` takes any road graph and place lookup |

Errors are `QueryError`, which serialises to the API's tagged bodies: `PlaceNotFound`, `NoRoute`, `EntityNotFound`. `status()` gives the HTTP status.

`api::handle(&atlas, method, path, query_pairs, body) -> Response {status, body}` implements the `/api` routes with the same decoding as `src/server/Http.ts`:

- `path` is the part after `/api`; a leading `/v1` is accepted.
- Invalid input returns 400 `{_tag:"BadRequest", part, message, hint}`.
- Unknown routes return 404 `{_tag:"NotFound"}`.

`tools::tools()` lists the 17 MCP tools exactly as `tools/list` serves them today: name, title, description, input and output schemas, annotations. `tools::call(&atlas, name, args)` dispatches a call and returns `Ok(structured result)` or a `ToolError`:

- `UnknownTool`
- `InvalidArguments`: answer with JSON-RPC `-32602`.
- `Failure(tagged body)`: answer with `isError: true`.

`wire::to_js_json(&Value)`, and `Response::body_text()`, write JSON exactly as `JSON.stringify` does. Use them for response bodies; see the number formatting note under Deltas.

## Tests

```sh
cargo gc test -p atlas-core
```

The tests use the real `data/`. Ported from TypeScript:

- `atlas.test.ts`: the engine, HTTP and MCP, and knowledge-layer parts. The page and discovery parts belong to `atlas-site`.
- `search-golden.test.ts`, with `search-queries.ts` as `tests/fixtures/search-queries.json`.
- `search-plan.test.ts`, as unit tests in `text.rs`.
- `planner.test.ts`
- `planner-tour.test.ts`

There is no `data-quality.test.ts` in the repo.

`tests/fixtures/parity.json` pins the sha256 of `data/atlas.json` and `data/roads.json`, and of each TypeScript answer. When the data changes, the parity test skips itself. The TypeScript engine is retired, so the fixture is frozen: it proves parity for the data it was recorded on.

## Deltas from the TypeScript engine

All 482 recorded requests match byte for byte. The approximations below matter only outside that set:

- **FTS5.** Search reimplements SQLite FTS5: the `porter unicode61 remove_diacritics 2` tokenizer, bm25 with column weights 10/4/3/1, prefix queries (which are stemmed, as in SQLite), and AND first with an OR fallback. Ties fall back to SQLite rowid order. Diacritic folding covers Latin-1, Latin Extended-A, ligatures, fullwidth forms and super/subscript digits. Other scripts keep their marks, whereas `unicode61` folds all of Unicode. The data has no such text today.
- **`localeCompare`.** Sorting entities by a text fact, and the planner's id tie-breaks, use an approximation of ICU root collation (`collate.rs`): punctuation, then digits, then letters case-insensitively, lower case first. Exotic punctuation or non-Latin text may order differently from V8 or JSC.
- **SQL tie order.** Where SQL left ties to the query plan, the engine uses what SQLite was seen to do. For example, area counts with equal `n` come in descending category order.
- **Number formatting.** `serde_json::to_string` writes some numbers in exponent form where JavaScript does not, for example a coordinate of 0.0000051 as `5.1e-6`. The value is the same. Write bodies with `wire::to_js_json` (or `Response::body_text`) for the exact bytes.
- **`Math.hypot` on wasm.** Native Rust `hypot` matched JavaScriptCore on 2,000 samples. On wasm, Rust uses its own libm, which can differ by one ulp. That can move a rounded distance when it sits exactly on .5. This was not observed, but it was not tested on wasm either.
- **BadRequest wording.** The shape (`_tag`, `part`, `message`, `hint`) is the same, but `message` is written by this crate, not by Effect Schema. Query numbers are parsed as decimal; hex or empty strings are rejected.

## Layout

| Module | What it holds |
|---|---|
| `model` | Serde types for `atlas.json` and `roads.json` |
| `wire` | Encoding helpers: JS numbers, sparse JSON vs positional postcard, ordered attribute maps, `to_js_json` |
| `bundle` | The `atlas.bin` format |
| `atlas` | `Atlas`, its lookups and spatial grid |
| `text`, `porter`, `fold`, `fts` | Query planning, the SQLite porter stemmer, Unicode folding, the FTS index and bm25 |
| `knowledge`, `catalogue` | The entity layer, entity types and URLs |
| `queries::*` | One module per endpoint group |
| `planner`, `planner::gates`, `planner::tour` | Goals, access gates, Held–Karp tours |
| `roads`, `geo` | A* over the road graph, geometry |
| `collate` | `localeCompare` |
| `api`, `tools` | HTTP routes and MCP tools |
