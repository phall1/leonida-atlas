# Edge latency

Shipped to `main`: `afe644c` cuts repeated JSON parsing, tokenization, vehicle lookups and route allocations; `c6ef4eb` adds static snapshots, normalized edge caching and bounded SQLite imports; `22a3589` makes the cache reject responses from an older Durable Object during rollout, adds more snapshots and extends the benchmark.

`bun run data:sql` produces 34 snapshots from the same Effect HTTP handlers and SQLite data that serve ordinary requests. Unparameterized catalog, entity defaults, GeoJSON, Scalar docs, OpenAPI and sitemap requests can skip the Durable Object, including via `/api/v1`. Dynamic GETs get deploy-scoped stale-while-revalidate and conditional `304`s. Health and parameterized requests still reach the store on a miss. The production baseline already negotiated Brotli and gzip: vehicles GeoJSON transferred 367,890 bytes with Brotli, 344,637 with gzip and 3,018,472 with identity at the observed IAD edge. Compression stays with Cloudflare.

## Measured

December 6, 2026, one Mac, GET timing through the complete decoded body. The first sample is reported separately by the harness; it is not assumed to be a cold start. There were zero unexpected responses in these runs.

| Run | GET cases | Sequential samples per case | Max case p50 / max case p99 | Mixed burst p50 / p99 | Burst rate |
|---|---:|---:|---:|---:|---:|
| Live baseline, before these changes | 35 | 5 | 85.98 / 222.16 ms | 27.29 / 249.35 ms, 4 clients | 66 req/s |
| Local Bun HTTP baseline, `0746ab1` | 35 | 30 | 32.81 / 35.50 ms | 19.96 / 149.47 ms, 8 clients | 250 req/s |
| Local Bun HTTP after query-only increment | 35 | 30 | 21.77 / 57.54 ms | 14.69 / 91.48 ms, 8 clients | 369 req/s |
| Final local Worker with SQLite DO and assets | 35 | 30 | 5.77 / 9.25 ms | 7.02 / 27.52 ms, 8 clients | 972 req/s |
| Final local Worker, extended suite | 47 | 100 | 24.24 / 32.00 ms | 14.12 / 278.89 ms, 16 clients | 737 req/s |

The final 35-case local Worker run took `/api/area` at 5 km from a 32.81 ms Bun baseline p50 to 5.77 ms, and vehicles GeoJSON from 10.95 ms to 2.16 ms. The new SQLite covering index is limited to area counts; the contract tests check counts against source coordinates. On a database version change, a snapshot served in 4.6 ms before the store import started. The 28.9 MB SQL import ran 438 statements in 30 transactions in 1.07 s; the longest transaction was 148 ms. That first dynamic health request still took 1.10 s.

The local Worker ran in `workerd` with a disk-backed SQLite Durable Object and the built `public` assets. The local Cache API did not produce hits, so dynamic results measured misses. Cache unit tests cover hits, stale refresh, failed refresh, duplicate parameter order, deploy/representation isolation and conditional GET. The Worker returned a bodyless `304` when revalidating a reordered query on the versioned alias. All 45 response comparisons against the unchanged Bun baseline matched for the query-only increment; all 57 extended comparisons between the final Worker and its Bun origin matched in status, media type and body. `bun run check` passed with 130 tests.

```sh
bun scripts/bench-latency.ts --target=live --iterations=5 --concurrency=4
bun run data:sql && bun run db:local
PORT=18832 bun src/local.ts
# In a separate shell:
bun scripts/bench-latency.ts --target=http://localhost:18832 --iterations=30 --concurrency=8
bun scripts/bench-latency.ts --target=http://localhost:18833 --compare=http://localhost:18832 --suite=extended
bun scripts/bench-latency.ts --target=http://localhost:18833 --suite=extended --iterations=100 --concurrency=16
```

## Remaining

The global targets are unverified. The live baseline used one vantage point and five sequential samples per case, too few for a reliable production p99. After the coordinator deploys, run the extended suite from several regions and measure cache hits, misses and first requests after a data update separately. The extended local run still missed the uncached chapter-plan p50 target (24.24 ms) and the 16-client burst p99 target. Query-dependent cache misses still go to one Durable Object, and a data-version import is still visible to its first dynamic caller.
