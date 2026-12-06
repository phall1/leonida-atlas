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

No legitimate structured source publishes the following. The atlas reports each as `unknown`, with `coverage` counts:

- Vehicle top speed, cargo capacity, and price for most vehicles.
- Mission rewards, prerequisites, givers and loadouts. Missions have chapter and published order only.
- Heist equipment, crew size and robbery prerequisites. There are 0 equipment records.
- Chapter availability for robbery targets, properties and most vehicles. Only a few, like the Thrax, have a sourced chapter.

## Agent readiness (isitagentready.com)

| | Level | Scored checks |
|---|---|---|
| Before | 0 | 0/13 |
| After | 5/5 Agent-Native | 12/13 |

The one failing check is **DNS-AID**. The SVCB records exist: `_index._agents`, `_mcp._agents` and `_a2a._agents` under `gta.phall.io`. They also resolve, but the scanner requires DNSSEC-validated answers. DNSSEC is a zone-wide setting for `phall.io`, so it was left off and reported instead of changed.
