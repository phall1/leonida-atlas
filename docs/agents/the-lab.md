# Flamingo Sky

- Shipped in `4dea347`: `/lab/flamingo-sky/` turns the Atlas's cocaine flamingo locations into shareable seeded constellations. Stars open sourced place details; the chart is explicitly fictional.
- Verified: `bun run check` after rebase (69 tests passed), `bun run build`, and headless Chrome against the local API rendered 18 stars from 125 mapped flamingos.
- Lab-specific build assets: 3.48 KB JavaScript and 2.11 KB CSS before compression. The existing global first-paint plugin injects the main map's shell and preloads into the lab page; the lab hides the shell, but avoiding those unnecessary downloads requires a change outside this lane's permitted edits.
- Completion pass: star and list controls expose record IDs to assistive technology so identically named flamingos remain distinguishable.
- Deployment is left to the coordinator. Atlas data and its source attribution remain the authority; constellation lines are invented visual connections, not game facts.
