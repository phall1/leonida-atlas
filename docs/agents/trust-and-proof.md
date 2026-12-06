# Trust and proof

| Commit | Shipped |
|---|---|
| `0082324` | In-process REST and MCP contract tests, dataset round trips and live discovery checks in CI |
| `7261f7a` | Deterministic search ranking and a 143-query player benchmark |
| `a1dcdbd` | Full area ancestry in search and a SHA-256 comparison of the published agent skill with its index |
| `370aec3` | Generated free-text REST inputs and tool execution on every supported MCP revision |

**Search:** On the same dataset and judgments, the top-five relevance score rose from **0.872 to 1.000**. Each query earns the fraction of its required relevant hits found, capped at one; the score averages those fractions. Judgments cover names, categories, layers and areas. These are authored queries, not traffic logs. “Fastest bike” measures retrieval of motorcycle spawns; it does not establish a speed record.

**Contracts:** All 20 published REST operations have request generators. The suite checks success bodies against the served OpenAPI schemas and checks structured 400, 404 and 422 responses. The schema suite round-trips the full dataset (30,093 places, 2,016 entities) and a minimal record for each of the 14 declared entity types. MCP tests cover `2025-03-26`, `2025-06-18`, `2025-11-25` and `2026-07-28` through the HTTP router.

**Verification:** `bun run check` passed (124 tests). All 17 probes in `bun scripts/check-agent-readiness.ts` passed against `https://gta.phall.io`. CI runs the local checks on pushes and pull requests, and the live probes on main pushes and manual runs. No deployment was performed by this lane.

**Remaining:** The server card advertises resources and prompts that stateless discovery does not advertise. The served OpenAPI omits the structured validation 400s that the router returns. The MCP suite exercises JSON responses; it does not certify SSE or session recovery across Worker isolates. Generated tests sample inputs; they do not prove the absence of server errors.
