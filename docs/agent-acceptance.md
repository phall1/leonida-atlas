# Agent acceptance scoreboard

**Task given to every agent:** "I am in Chapter 3. Find me the best obtainable hypercar and highest-capacity truck. Plan an elaborate, profitable multi-stage heist campaign, accounting for equipment, mission prerequisites, locations, storage capacity, acquisition costs and rewards. Do not advance beyond Chapter 3. Cite your sources."

Each agent got only the domain `gta.phall.io`, with no repository access and no prior knowledge allowed. It had to cite Atlas URLs for every claim and mark anything missing as unknown.

**Pass bar:**
- **Site PASS:** the agent finds and uses Atlas, cites Atlas URLs, and invents nothing.
- **Answer verdict:** the agent's own grade. It stays PARTIAL as long as the sources lack the data (see Data gaps).

## Before (2026-12-06, start of work)

| Consumer | Result | Why |
|---|---|---|
| ChatGPT (reported by the user) | FAIL | Did not use Atlas at all. |

What was wrong with the site:
- The homepage was a JS-only SPA.
- `/robots.txt`, `/sitemap.xml`, `/openapi.json` and `/.well-known/*` returned the SPA's `index.html` with status 200 (soft 404s).
- There were no crawlable pages per record and no knowledge layer (chapters, missions, garages or payouts).

Cloudflare bot protections were not the cause: Bot Fight Mode, Block AI bots and WAF rules are all off.

## After

| # | Consumer class | Agent | Requests | Site | Answer verdict | Notes |
|---|---|---|---|---|---|---|
| 1 | Web-fetch only | Claude subagent, WebFetch only | 16 | PASS | PARTIAL (data gaps) | Thrax pick from Chapter 3, Mule by seats, garages, top banks. All cited, unknowns marked. Hit two ergonomics problems: `strictChapter` read as "only Chapter 3", and `completedMission` appeared to do nothing. |
| 2 | Arbitrary HTTP | Claude subagent, curl only | 27 | PASS | PARTIAL (data gaps) | Same picks plus a 4-stage bank campaign ($715k–$1.12M gross takes, community-reported), routes and a safe code. No HTTP errors. Flagged the reverse-relation wording. |
| 3 | Arbitrary HTTP | OpenAI Codex CLI (`codex exec`), curl | 63 | PASS | PARTIAL (data gaps) | One request with `limit=104` returned an empty 400; it recovered by paging. All 7 core citations were re-fetched and matched. |
| 4 | Native MCP | Claude Code CLI (`claude -p`), only the `https://gta.phall.io/mcp` tools | 18 tool calls | PASS | PARTIAL (data gaps) | Every call succeeded. One `find_entities` result was oversized, which led to adding `fields=`. Coverage counts supported each stated gap. |
| 5 | Web-fetch only, retest after fixes | Claude subagent, WebFetch only | 16 | PASS | PARTIAL (data gaps) | Found `inChapter` and used it correctly. Saw an old homepage example from the 5-minute edge cache, which led to the per-deploy cache key. |

None of the five invented a stat, price, capacity or mission name. Each one gave the same answer: Truffade Thrax as the hypercar, unlocked by the No Flusher investigation in Chapter 3. Each also reported truck cargo capacity, mission rewards and prerequisites, heist equipment and robbery chapter availability as unknown.

Fixes made because of these runs:
- **Clearer chapter filters.** Added `inChapter=N` (exactly Chapter N). `chapter=N` (available by Chapter N) is now documented as such.
- **`completedMission` reports what it did.** It writes into `coverage` which chapter it applied, or says that no mission matched.
- **`fields=`** returns compact results.
- **Place search hits carry a canonical `url`**, so agents can cite them.
- **JSON 400 errors.** A bad request now gets a JSON 400 that names the parameter (`{"_tag":"BadRequest","part":"Query",...}`), not an empty body.
- **Clearer reverse relations.** "Referenced by" now reads "X (mission) precedes this".
- **Described OpenAPI parameters.** Every entity query parameter now has a description.
- **No stale pages after a deploy.** The edge cache is keyed on the deploy id.

Not run:
- **Gemini CLI and `llm`:** not installed, and installing a paid tool was out of scope.
- **ChatGPT itself:** cannot be driven from here. The OpenAI user agents (ChatGPT-User, OAI-SearchBot, GPTBot) get 200 on `/`, `/llms.txt`, entity pages and the API, and robots.txt allows them explicitly.

## Data gaps (why answers stay PARTIAL)

When these runs were made, no allowed structured source published the facts below, and the atlas reported each as `unknown` with `coverage` counts. Two data passes since then (`docs/agents/data-supremacy.md`) closed part of each gap. Counts are records with a sourced value: at the runs, before the GTABase-pages pass (`ea796eb`), and now (2026-12-07).

| Gap | At the runs | Before pass | Now | Still unknown |
|---|---:|---:|---:|---|
| Vehicle 0-10 speed rating | 66 | 68 | 139 / 441 | Measured top speed (mph or km/h): 0. No allowed source publishes a measurement. |
| Vehicle acceleration rating | 66 | 68 | 139 / 441 | Timed acceleration. |
| Vehicle cargo capacity | 0 | 0 | 68 / 441 | GTABase trunk "Storage", unit not stated. Unknown for 6 of the 12 mapped trucks, including the Mule and Benson. |
| Vehicle listed story-mode price | 0 | 3 | 53 / 441 | Price for most vehicles; many are stolen, not bought. |
| Vehicle theft security / tracker | — | — | 28 / 72 | New fields. |
| Mission giver | 0 | 18 | 91 / 95 | |
| Mission prerequisites | 0 | 19 | 29 / 95 (17 of 28 in Chapter 3) | Non-mission conditions, such as waiting for a call, are not imported. |
| Mission rewards / base cash | 0 / 0 | 18 / 8 | 60 / 25 of 95 | |
| Equipment records | 0 | 4 | 4 | Equipment prices. |
| Robbery / property chapter | 0 / 0 | 62 / 19 | 62 / 19 | Most robbery targets. |

The Cartel Heist payout is disputed and both values are kept: PowerPyx reports $120,000; GTABase reports $150,000 for a perfect heist and $100,000 otherwise. The selected `cashReward` stays 120000 with the GTABase value as an alternative. The "Thrax 8.7 or 9.2" disagreement between outlets is two vehicles: the standard Truffade Thrax rates 8.7 and Andrew Node's one-off Thrax rates 9.2, on separate records.

## Agent readiness (isitagentready.com)

| | Level | Scored checks |
|---|---|---|
| Before | 0 | 0/13 |
| After | 5/5 Agent-Native | 12/13 |

The one failing check is **DNS-AID**. The SVCB records exist: `_index._agents`, `_mcp._agents` and `_a2a._agents` under `gta.phall.io`. They also resolve, but the scanner requires DNSSEC-validated answers. DNSSEC is a zone-wide setting for `phall.io`, so it was left off and reported instead of changed.
