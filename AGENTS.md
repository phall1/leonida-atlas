# Agent notes

- Toolchain: Bun, Effect 4.2 (`effect/http-api`, `effect/ai` McpServer, `effect/ui`, `effect/sql`), TypeScript 7 patched by `@effect/tsgo` (`bun run prepare`), oxlint, Alchemy 2 beta.
- Validate with `bun run check` (tsc with Effect diagnostics as errors, then oxlint type-aware, then `bun test`).
- One contract: change a query or result in `src/domain/Queries.ts`, then the `Atlas` service, then `src/api/Api.ts` and `src/server/Tools.ts` together. The web client derives from `LeonidaApi`.
- Storage is the SQLite in the `AtlasStore` Durable Object. The schema is in `src/atlas/schema.sql`, and every import drops and rebuilds all tables. Change the schema and the emitter (`scripts/build/sql.ts`) together, then run `bun run data:sql` so the version changes.
- Deploy: `bun run deploy` (Alchemy profile `phux`; state is local in `.alchemy/`, which is gitignored). The `phux` token has no D1 permission, which is why storage uses a Durable Object.
- Local port 8787 belongs to phux on this machine; the local server uses 8791.
- Headless browser checks: Chrome with `--use-angle=swiftshader` renders MapLibre. MapLibre's CSS forces `position: relative` on its container, so mount it inside a sized wrapper.
- A data change makes the Durable Object re-import on its next start: about 20 s for 30k places, inside `blockConcurrencyWhile` (30 s limit). `bun run deploy` warms it. If the data grows a lot, split the import across requests or alarms.
