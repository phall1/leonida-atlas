import type { Region, RegionKind } from "../../src/domain/Atlas.ts"
import { slug } from "./taxonomy.ts"

interface Labelled {
  readonly x: number
  readonly y: number
  readonly area: ReadonlyArray<string>
}

/**
 * Names the area around any point. gtadb's thousands of community landmarks
 * carry explicit "Name, Neighbourhood, District" names, so the nearest few vote
 * on the area; where none are near, the nearest GTAVIMap region label is used.
 */
export class AreaIndex {
  private readonly cell = 500
  private readonly grid = new Map<string, Array<Labelled>>()

  constructor(
    labelled: ReadonlyArray<Labelled>,
    private readonly regions: ReadonlyArray<Region>
  ) {
    for (const point of labelled) {
      const key = this.key(point.x, point.y)
      const bucket = this.grid.get(key)
      if (bucket) bucket.push(point)
      else this.grid.set(key, [point])
    }
  }

  private key(x: number, y: number) {
    return `${Math.floor(x / this.cell)}:${Math.floor(y / this.cell)}`
  }

  private near(x: number, y: number, radius: number) {
    const found: Array<{ point: Labelled; d: number }> = []
    const span = Math.ceil(radius / this.cell)
    const cx = Math.floor(x / this.cell)
    const cy = Math.floor(y / this.cell)
    for (let i = -span; i <= span; i++) {
      for (let j = -span; j <= span; j++) {
        for (const point of this.grid.get(`${cx + i}:${cy + j}`) ?? []) {
          const d = Math.hypot(point.x - x, point.y - y)
          if (d <= radius) found.push({ point, d })
        }
      }
    }
    return found.sort((a, b) => a.d - b.d)
  }

  areaOf(x: number, y: number): ReadonlyArray<string> {
    const neighbours = this.near(x, y, 900).slice(0, 7)
    if (neighbours.length > 0) {
      const votes = new Map<string, { area: ReadonlyArray<string>; weight: number }>()
      for (const { point, d } of neighbours) {
        const key = point.area.join("|")
        const vote = votes.get(key) ?? { area: point.area, weight: 0 }
        vote.weight += 1 / (60 + d)
        votes.set(key, vote)
      }
      const best = [...votes.values()].sort((a, b) => b.weight - a.weight)[0]
      if (best && best.area.length > 0) return best.area
    }
    return this.fromRegions(x, y)
  }

  private fromRegions(x: number, y: number): ReadonlyArray<string> {
    const pick = (kinds: ReadonlyArray<RegionKind>, radius: number) => {
      let best: Region | undefined
      let bestD = radius
      for (const region of this.regions) {
        if (!kinds.includes(region.kind)) continue
        const d = Math.hypot(region.position.x - x, region.position.y - y)
        if (d < bestD) {
          best = region
          bestD = d
        }
      }
      return best?.name
    }
    const parts = [
      pick(["neighborhood"], 1500),
      pick(["district", "city", "island"], 4500),
      pick(["county"], 14000)
    ].filter((name): name is string => name !== undefined)
    return [...new Set(parts)]
  }
}

interface RegionMarker {
  readonly key: string
  readonly title: string
  readonly x: number
  readonly y: number
  readonly minZoom: number
  readonly importance?: string
}

const kindOf = (marker: RegionMarker): RegionKind => {
  const name = marker.title
  if (name === "Leonida") return "state"
  if (name.endsWith("County")) return "county"
  if (/(Key|Keys|Island|Islands|Sandbars)$/.test(name)) return "island"
  if (/(Lake|Reservoir|Bay|Gulf|Swamp|Canyon|Park|Springs|Point)/.test(name) && marker.minZoom >= 10) return "nature"
  if (marker.minZoom <= 9) return "city"
  if (marker.minZoom <= 11) return "district"
  return "neighborhood"
}

export const regionsFromGtavimap = (markers: ReadonlyArray<RegionMarker>): ReadonlyArray<Region> =>
  markers.map((marker) => {
    const kind = kindOf(marker)
    return {
      id: slug(marker.title),
      name: marker.title,
      kind,
      position: { x: marker.x, y: marker.y },
      importance: marker.importance === "major" ? 3 : marker.importance === "regional" ? 2 : kind === "neighborhood" ? 0 : 1,
      sources: ["gtavimap"]
    }
  })
