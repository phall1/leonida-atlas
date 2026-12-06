export interface Star {
  readonly id: string
  readonly name: string
  readonly x: number
  readonly y: number
}

export interface Feature {
  readonly id: string
  readonly geometry: { readonly coordinates: readonly [number, number] }
  readonly properties: { readonly category: string; readonly name: string }
}

/** Project coordinates uniformly: the constellation preserves the relative geography. */
export function project(features: ReadonlyArray<Feature>): Array<Star> {
  const points = features.filter((f) => f.properties.category === "cocaine-flamingos" &&
    Number.isFinite(f.geometry.coordinates[0]) && Number.isFinite(f.geometry.coordinates[1]))
  if (!points.length) return []
  const xs = points.map((p) => p.geometry.coordinates[0])
  const ys = points.map((p) => p.geometry.coordinates[1])
  const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys)
  const scale = 700 / (Math.max(maxX - minX, maxY - minY) || 1)
  return points.map((p) => ({
    id: p.id, name: p.properties.name,
    x: 400 + (p.geometry.coordinates[0] - (minX + maxX) / 2) * scale,
    y: 400 - (p.geometry.coordinates[1] - (minY + maxY) / 2) * scale
  })).sort((a, b) => a.id.localeCompare(b.id))
}

/** A seed selects a subset, then links each star to its nearest earlier star. */
export function constellation(stars: ReadonlyArray<Star>, seed: string, size = 18): { stars: Array<Star>; edges: Array<readonly [Star, Star]> } {
  const hash = (text: string) => {
    let h = 2166136261
    for (const c of text) h = Math.imul(h ^ c.charCodeAt(0), 16777619)
    return h >>> 0
  }
  const selected = [...stars].sort((a, b) => hash(`${seed}:${a.id}`) - hash(`${seed}:${b.id}`) || a.id.localeCompare(b.id)).slice(0, size)
  const edges: Array<readonly [Star, Star]> = []
  selected.forEach((star, index) => {
    if (!index) return
    const nearest = selected.slice(0, index).reduce((best, candidate) =>
      Math.hypot(candidate.x - star.x, candidate.y - star.y) < Math.hypot(best.x - star.x, best.y - star.y) ? candidate : best)
    edges.push([star, nearest])
  })
  return { stars: selected, edges }
}
