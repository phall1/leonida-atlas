/**
 * Fetching world files: gzipped tiles inflated with `DecompressionStream`, a
 * small priority queue so the nearest tiles arrive first, and cancellation
 * for tiles nobody wants any more.
 */
import { decodeTile, type Manifest, type PoiFile, type Tile } from "./format.ts"

export const inflate = async (response: Response): Promise<Uint8Array> => {
  if (!response.ok || !response.body) throw new Error(`HTTP ${response.status}`)
  // Servers may already have decoded a gzip-encoded response; check the magic bytes.
  const raw = new Uint8Array(await response.arrayBuffer())
  if (raw[0] !== 0x1f || raw[1] !== 0x8b) return raw
  const stream = new Blob([raw]).stream().pipeThrough(new DecompressionStream("gzip"))
  return new Uint8Array(await new Response(stream).arrayBuffer())
}

export const fetchManifest = async (base: string): Promise<Manifest> => {
  const response = await fetch(`${base}/world.json`)
  if (!response.ok) throw new Error(`world manifest: HTTP ${response.status}`)
  return (await response.json()) as Manifest
}

export const fetchPois = async (base: string, key: string): Promise<PoiFile | undefined> => {
  const response = await fetch(`${base}/p/${key}.json`)
  // A missing file is a 404 in production, an HTML fallback in development.
  if (!response.ok || !(response.headers.get("content-type") ?? "").includes("json")) return undefined
  return (await response.json()) as PoiFile
}

type Job = { readonly key: string; priority: number; readonly resolve: (tile: Tile) => void; readonly reject: (e: unknown) => void; controller?: AbortController }

/** Loads tiles, at most `concurrency` at a time, lowest priority value first. */
export class TileQueue {
  private readonly waiting = new Map<string, Job>()
  private readonly running = new Map<string, Job>()
  bytes = 0
  loaded = 0

  constructor(private readonly url: (key: string) => string, private readonly concurrency = 6) {}

  /** Requests a tile, or re-prioritises one already waiting. */
  request(key: string, priority: number, done: (tile: Tile) => void, failed: (e: unknown) => void) {
    const queued = this.waiting.get(key)
    if (queued) {
      queued.priority = Math.min(queued.priority, priority)
      return
    }
    if (this.running.has(key)) return
    this.waiting.set(key, { key, priority, resolve: done, reject: failed })
    this.pump()
  }

  /** Lowers every waiting job's claim; jobs not re-requested soon are dropped by `prune`. */
  prune(wanted: ReadonlySet<string>) {
    for (const key of this.waiting.keys()) if (!wanted.has(key)) this.waiting.delete(key)
  }

  get pending() {
    return this.waiting.size + this.running.size
  }

  private pump() {
    while (this.running.size < this.concurrency && this.waiting.size > 0) {
      let best: Job | undefined
      for (const job of this.waiting.values()) if (!best || job.priority < best.priority) best = job
      if (!best) return
      this.waiting.delete(best.key)
      this.running.set(best.key, best)
      const job = best
      job.controller = new AbortController()
      fetch(this.url(job.key), { signal: job.controller.signal })
        .then(async (response) => {
          const bytes = await inflate(response)
          this.bytes += Number(response.headers.get("content-length") ?? bytes.length)
          this.loaded += 1
          return decodeTile(bytes)
        })
        .then(job.resolve, job.reject)
        .finally(() => {
          this.running.delete(job.key)
          this.pump()
        })
    }
  }
}
