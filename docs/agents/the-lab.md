# Flamingo Sky

- Shipped in `4dea347`: `/lab/flamingo-sky/` turns the Atlas's cocaine flamingo locations into shareable seeded constellations. Stars open sourced place details; the chart is explicitly fictional.
- Verified: `bun run check` after rebase (69 tests passed), `bun run build`, and headless Chrome against the local API rendered 18 stars from 125 mapped flamingos.
- Lab-specific build assets: 3.48 KB JavaScript and 2.11 KB CSS before compression. The existing global first-paint plugin injects the main map's shell and preloads into the lab page; the lab hides the shell, but avoiding those unnecessary downloads requires a change outside this lane's permitted edits.
- Completion pass: star and list controls expose record IDs to assistive technology so identically named flamingos remain distinguishable.
- Deployment is left to the coordinator. Atlas data and its source attribution remain the authority; constellation lines are invented visual connections, not game facts.

## DRIFT

**Shipped:** `068ac52` and `32dfd16` to `main`. At [DRIFT](https://gta.phall.io/lab/drift/) after deployment, tune a daily UTC or custom frequency, decode five collectible names, and watch each revealed stop trace a line across the Atlas coastline. The receiver has optional synthesized audio, a touch-operated cipher dial, paid hints, local progress, and spoiler-free results and PNG field cards. Reveals include position confidence, source licences, and canonical record links.

**Verified:** `bun run check` after each rebase (145 tests passed), and `bun run build`. Headless Chrome against the rebuilt local Atlas DB exercised all five stops, penalty recovery after reload, paid band scan, audio controls, dial, chart zoom, pinned share links, PNG download, and recovery from an API failure. Layouts checked at 320, 390, and 1440 CSS pixels.

**Measured:** 768 distinct collectible names in the local dataset. At 390 × 844, the first lock button ended at y=523 and the receiver was playable at 76 ms in one cold local Chrome run. Built HTML and its JavaScript total about 75 kB gzip before data requests; the coastline loads after the puzzle is playable. The lab makes no main-map shell or world-pack requests.

**Remaining:** coordinator deployment and a live smoke test. Native sharing and audio on physical iOS hardware were not checked. Shared seeds pin the date or custom frequency; replay also depends on the current Atlas dataset.

**Local preview:** Run `bun run db:local && PORT=8916 bun src/local.ts`, then `bunx vite preview --config src/lab/drift/vite.local.ts --port 8917 --strictPort` after building. Open `http://localhost:8917/lab/drift/`. If 8916 is busy, pick a free API port and pass it as `DRIFT_ATLAS_PORT` to Vite as well.
