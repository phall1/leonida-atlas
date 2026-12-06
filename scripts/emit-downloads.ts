/**
 * Writes the bulk downloads into `public/downloads/`: the whole dataset as
 * JSON, entities and places as NDJSON, places as GeoJSON, a manifest with the
 * data version and SHA-256 checksums, and an index page. Offline.
 */
import { mkdirSync, writeFileSync } from "node:fs"
import { AtlasData } from "../src/domain/Atlas.ts"
import { Schema } from "effect"
import { SITE } from "../src/domain/Catalogue.ts"
import { toLngLat } from "../src/domain/World.ts"

const root = new URL("../", import.meta.url).pathname
const out = `${root}public/downloads`
const atlas = Schema.decodeUnknownSync(AtlasData)(await Bun.file(`${root}data/atlas.json`).json())
const { version } = (await Bun.file(`${root}public/data/atlas-version.json`).json()) as { version: string }

const files: Array<{ name: string; description: string; mediaType: string; body: string }> = [
  { name: "atlas.json", description: "Everything: sources, layers, categories, regions, places, vehicles, weapons, species and entities.", mediaType: "application/json", body: JSON.stringify(atlas) },
  { name: "entities.ndjson", description: "One knowledge-layer entity per line (facts with status and source, relations).", mediaType: "application/x-ndjson", body: atlas.entities.map((e) => JSON.stringify(e)).join("\n") + "\n" },
  { name: "places.ndjson", description: "One place per line.", mediaType: "application/x-ndjson", body: atlas.places.map((p) => JSON.stringify(p)).join("\n") + "\n" },
  {
    name: "places.geojson",
    description: "Places as a GeoJSON FeatureCollection. Coordinates are game metres mapped to degrees near (0, 0) (1 degree = 111,319.49 m), as the web map draws them; the original x/y are in properties.",
    mediaType: "application/geo+json",
    body: JSON.stringify({
      type: "FeatureCollection",
      features: atlas.places.map((p) => ({
        type: "Feature",
        id: p.id,
        geometry: { type: "Point", coordinates: toLngLat(p.position).map((v) => Math.round(v * 1e7) / 1e7) },
        properties: { id: p.id, name: p.name, category: p.category, x: p.position.x, y: p.position.y, z: p.position.z ?? null, area: p.area, confidence: p.confidence, sources: p.sources, url: `${SITE}/places/${p.id}` }
      }))
    })
  }
]

const sha256 = (text: string) => new Bun.CryptoHasher("sha256").update(text).digest("hex")
mkdirSync(out, { recursive: true })
const manifest = {
  name: "Leonida Atlas dataset",
  version,
  builtAt: atlas.builtAt,
  licence: "Each record carries its sources; licences per source are in `sources` inside atlas.json and at https://gta.phall.io/api/overview. Facts derived from GTA Atlas are CC BY-SA 4.0; gtadb.org and gta6help data are CC BY 4.0.",
  files: files.map((f) => {
    writeFileSync(`${out}/${f.name}`, f.body)
    return { name: f.name, url: `${SITE}/downloads/${f.name}`, mediaType: f.mediaType, bytes: Buffer.byteLength(f.body), sha256: sha256(f.body), description: f.description }
  }),
  sources: atlas.sources.map((s) => ({ id: s.id, name: s.name, url: s.url, license: s.license, attribution: s.attribution }))
}
writeFileSync(`${out}/manifest.json`, JSON.stringify(manifest, null, 2))
const row = (f: (typeof manifest.files)[number]) =>
  `<tr><td><a href="${f.name}">${f.name}</a></td><td>${(f.bytes / 1e6).toFixed(1)} MB</td><td><code>${f.sha256}</code></td><td>${f.description}</td></tr>`
writeFileSync(`${out}/index.html`, `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Downloads · Leonida Atlas</title><link rel="canonical" href="${SITE}/downloads/">
<meta name="description" content="The whole Leonida Atlas dataset for offline use: JSON, NDJSON and GeoJSON, version ${version}.">
<style>body{font:16px/1.55 ui-sans-serif,system-ui,sans-serif;color:#d6e0e6;background:#0b1d2a;max-width:60rem;margin:0 auto;padding:2rem 1.25rem}a{color:#7dd3fc}h1{color:#fff}table{border-collapse:collapse;font-size:.9rem}td,th{border-bottom:1px solid #ffffff1a;padding:.4rem;text-align:left;vertical-align:top}code{font-size:.75rem;word-break:break-all}</style></head>
<body><p><a href="/">Leonida Atlas</a></p><h1>Downloads</h1>
<p>Data version <code>${version}</code>, built ${atlas.builtAt}. Checksums and licences are in <a href="manifest.json">manifest.json</a>. Every record names its sources; see <a href="/api/overview">/api/overview</a> for each source's licence.</p>
<table><thead><tr><th>File</th><th>Size</th><th>SHA-256</th><th>Contents</th></tr></thead><tbody>${manifest.files.map(row).join("")}</tbody></table>
</body></html>
`)
console.log(`downloads ${version}: ${manifest.files.map((f) => `${f.name} ${(f.bytes / 1e6).toFixed(1)} MB`).join(", ")}`)
