/**
 * Canonical, server-rendered pages for every entity, place and category, so a
 * plain fetcher (no JS) can read and cite them. Each page is a `Doc`, served
 * as HTML or Markdown by `Http.ts`.
 */
import type { Catalog, PlaceDetail } from "../domain/Queries.ts"
import type { Category } from "../domain/Atlas.ts"
import { entityUrl, placeUrl, SITE, STATUS_MEANINGS, type TypeSpec } from "../domain/Catalogue.ts"
import type { EntityDetail, Fact, TypesResult } from "../domain/Knowledge.ts"
import type { Block, Doc } from "./Render.ts"

export const formatValue = (f: Pick<Fact, "value" | "unit">) => {
  if (f.value === null) return "unknown"
  const v = Array.isArray(f.value) ? f.value.join("; ") : typeof f.value === "number" ? f.value.toLocaleString("en-US") : String(f.value)
  if (!f.unit) return v
  return f.unit === "$" ? `$${v}` : `${v} ${f.unit}`
}

const link = (name: string, url: string) => `[${name.replace(/[[\]]/g, "")}](${url.replace(SITE, "")})`

const SCHEMA_TYPE: Record<string, string> = {
  vehicle: "Vehicle",
  robbery: "Place",
  property: "Accommodation",
  region: "Place",
  character: "Person",
  chapter: "CreativeWork",
  mission: "CreativeWork",
  collectible: "Collection",
  business: "Organization"
}

const DATASET = { "@type": "Dataset", name: "Leonida Atlas", url: SITE }

export const entityDoc = (detail: EntityDetail, spec: TypeSpec): Doc => {
  const e = detail.entity
  const known = e.facts.filter((f) => f.status !== "unknown")
  const relatedByTarget = new Map(detail.related.map((r) => [r.id, r]))
  const blocks: Array<Block> = [
    {
      ul: [
        `Id: \`${e.id}\` · type [${spec.name}](/${spec.path}) · JSON: [/api/entities/${e.id}](/api/entities/${encodeURIComponent(e.id)})`,
        `Verification: **${e.verification}** · Sources: ${e.sources.map((s) => `\`${s}\``).join(", ") || "none"} · Updated: ${e.updatedAt || "unknown"} · Game version: ${e.gameVersion}`,
        `Available from chapter: ${e.chapter ?? "unknown (no source says)"}`,
        ...(e.position ? [`Position: x ${e.position.x}, y ${e.position.y} (game metres)${e.area ? ` in ${e.area.join(", ")}` : ""} · [on the map](/?place=${encodeURIComponent(e.relations.find((r) => r.target.startsWith("place:"))?.target.slice(6) ?? "")})`] : [])
      ]
    },
    { h2: "Facts" },
    known.length > 0
      ? { table: { head: ["Fact", "Value", "Status", "Source", "Note"], rows: known.map((f) => [f.label, formatValue(f), f.status, f.source ?? "", f.note ?? ""]) } }
      : { p: "No source records any fact for this entity beyond its name." },
    { h2: "Unknown" },
    {
      p: detail.unknown.length > 0
        ? `No source this atlas uses records: ${e.facts.filter((f) => f.status === "unknown").map((f) => f.label).join(", ")}. These are unknown, not zero or false.`
        : "Every fact this type can carry is known for this entity."
    }
  ]
  if (e.relations.length > 0) {
    blocks.push({ h2: "Relations" }, {
      table: {
        head: ["Relation", "Target", "Status", "Note"],
        rows: e.relations.map((r) => {
          const target = relatedByTarget.get(r.target)
          return [r.rel, `${link(r.targetName, r.targetUrl)}${target?.area ? ` (${target.area.join(", ")})` : ""}`, r.status, r.note ?? ""]
        })
      }
    })
  }
  if (detail.referencedBy.length > 0) {
    blocks.push({ h2: "Referenced by" }, { ul: detail.referencedBy.map((r) => `${link(r.from.name, r.from.url)} (${r.from.type}) ${r.rel} this`) })
  }
  blocks.push({ h2: "Citations" }, { ul: detail.citations.map((c) => `[${c.name}](${c.url}), ${c.license}, retrieved ${c.retrievedAt}`) })
  return {
    title: e.name,
    description: e.summary,
    canonical: e.url,
    blocks,
    alternates: [["application/json", `/api/entities/${encodeURIComponent(e.id)}`, "JSON"]],
    jsonLd: {
      "@context": "https://schema.org",
      "@type": SCHEMA_TYPE[e.type] ?? "Thing",
      "@id": e.url,
      name: e.name,
      url: e.url,
      description: e.summary,
      identifier: e.id,
      isPartOf: DATASET,
      dateModified: e.updatedAt || undefined,
      additionalProperty: known.map((f) => ({ "@type": "PropertyValue", propertyID: f.key, name: f.label, value: Array.isArray(f.value) ? f.value.join("; ") : f.value, ...(f.unit ? { unitText: f.unit } : {}) }))
    }
  }
}

export const entityIndexDoc = (spec: TypeSpec, items: ReadonlyArray<{ readonly id: string; readonly name: string }>, info: TypesResult["types"][number] | undefined): Doc => ({
  title: spec.plural,
  description: `${spec.description} ${items.length} records.`,
  canonical: `${SITE}/${spec.path}`,
  alternates: [["application/json", `/api/entities?type=${spec.type}&limit=100`, "JSON"]],
  blocks: [
    ...(spec.gap ? [{ p: `**Gap:** ${spec.gap}` }] : []),
    ...(info && info.attributes.length > 0
      ? [{ h2: "Coverage" }, { table: { head: ["Fact", "Known", "Unknown", "Meaning"], rows: info.attributes.map((a) => [a.label, String(a.known), String(a.unknown), a.description]) } }]
      : []),
    { h2: "Records" },
    items.length > 0 ? { ul: items.map((i) => link(i.name, entityUrl(spec.type, i.id.slice(spec.type.length + 1)))) } : { p: "No records yet." },
    { p: `Filter and sort these with [/api/entities?type=${spec.type}](/api/entities?type=${spec.type}) (see [/api/docs](/api/docs)).` }
  ]
})

export const typesDoc = (types: TypesResult): Doc => ({
  title: "Data types and coverage",
  description: "Every entity type in the knowledge layer, the facts it can carry, and how many records actually know each fact. Unknown means no source records it.",
  canonical: `${SITE}/types`,
  alternates: [["application/json", "/api/types", "JSON"]],
  blocks: [
    { h2: "Verification statuses" },
    { table: { head: ["Status", "Meaning"], rows: STATUS_MEANINGS.map((s) => [`\`${s.status}\``, s.meaning]) } },
    ...types.types.flatMap((t): Array<Block> => [
      { h2: `${t.name} (${t.count})` },
      { p: `${t.description} [Browse](/${t.url.replace(`${SITE}/`, "")}) · [JSON](/api/entities?type=${t.type})${t.gap ? ` · **Gap:** ${t.gap}` : ""}` },
      ...(t.attributes.length > 0 ? [{ table: { head: ["Fact key", "Known", "Unknown"], rows: t.attributes.map((a) => [`\`${a.key}\`${a.unit ? ` (${a.unit})` : ""}`, String(a.known), String(a.unknown)]) } }] : [])
    ])
  ]
})

export const placeDoc = (d: PlaceDetail): Doc => {
  const p = d.hit.place
  const status = p.confidence === "game-files" ? "confirmed" : p.confidence === "community" ? "community-reported" : "estimated"
  const attrs = Object.entries(p.attributes)
  return {
    title: p.name,
    description: `${d.category.name} in ${p.area.join(", ") || "Leonida"}.${p.description ? ` ${p.description}` : ""}`,
    canonical: placeUrl(p.id),
    alternates: [["application/json", `/api/places/${encodeURIComponent(p.id)}`, "JSON"]],
    blocks: [
      {
        ul: [
          `Id: \`${p.id}\` · category [${d.category.name}](/categories/${d.category.id}) · layer \`${d.hit.layer}\``,
          `Position: x ${p.position.x}, y ${p.position.y}${p.position.z !== undefined ? `, z ${p.position.z}` : ""} (game metres) · [open on the map](/?place=${encodeURIComponent(p.id)})`,
          `Verification: **${status}** (confidence \`${p.confidence}\`) · Sources: ${p.sources.map((s) => `\`${s}\``).join(", ")}`,
          ...(p.hint ? [`Hint: ${p.hint}`] : []),
          ...(p.realWorld ? [`Real-world counterpart: ${p.realWorld.name} (${p.realWorld.lat}, ${p.realWorld.lng})`] : []),
          ...(d.vehicle ? [`Vehicle: ${link(d.vehicle.name, entityUrl("vehicle", d.vehicle.id))}`] : [])
        ]
      },
      ...(attrs.length > 0 ? [{ h2: "Attributes" }, { table: { head: ["Attribute", "Value"], rows: attrs.map(([k, v]) => [k, String(v)]) } }] : []),
      { h2: "Nearby" },
      { ul: d.nearby.map((h) => `${link(h.place.name, placeUrl(h.place.id))}: ${h.categoryName}, ${h.distance ?? "?"} m ${h.direction ?? ""}`) },
      { h2: "Citations" },
      { ul: d.sources.map((s) => `[${s.name}](${s.url}), ${s.license}, retrieved ${s.retrievedAt}`) }
    ],
    jsonLd: {
      "@context": "https://schema.org",
      "@type": "Place",
      "@id": placeUrl(p.id),
      name: p.name,
      description: p.description,
      isPartOf: DATASET,
      containedInPlace: p.area.length > 0 ? { "@type": "Place", name: p.area.join(", ") } : undefined
    }
  }
}

const PAGE = 500

export const categoryDoc = (c: Category, places: ReadonlyArray<{ readonly id: string; readonly name: string }>, page: number): Doc => {
  const pages = Math.max(1, Math.ceil(places.length / PAGE))
  const slice = places.slice((page - 1) * PAGE, page * PAGE)
  return {
    title: c.name,
    description: `${c.description} ${places.length} places.`,
    canonical: `${SITE}/categories/${c.id}${page > 1 ? `?page=${page}` : ""}`,
    alternates: [["application/json", `/api/search?q=${encodeURIComponent(c.name)}&category=${c.id}&limit=200`, "JSON"]],
    blocks: [
      { p: `Layer \`${c.layer}\`${c.collectible ? ` · collectible set${c.total ? ` of ${c.total}` : ""}` : ""}${pages > 1 ? ` · page ${page} of ${pages}` : ""}.` },
      { ul: slice.map((p) => link(p.name, placeUrl(p.id))) },
      ...(pages > 1 ? [{ p: Array.from({ length: pages }, (_, i) => `[page ${i + 1}](/categories/${c.id}?page=${i + 1})`).join(" · ") }] : [])
    ]
  }
}

export const categoriesDoc = (catalog: Catalog): Doc => ({
  title: "Place categories",
  description: `All ${catalog.categories.length} categories of places, by layer.`,
  canonical: `${SITE}/categories`,
  alternates: [["application/json", "/api/catalog", "JSON"]],
  blocks: catalog.layers.flatMap((l): Array<Block> => [
    { h2: l.name },
    { p: l.description },
    { ul: catalog.categories.filter((c) => c.layer === l.id).map((c) => `${link(c.name, `/categories/${c.id}`)} (${c.count})`) }
  ])
})
