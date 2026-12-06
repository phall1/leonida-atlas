/**
 * Downloads (and caches) the gtadb.org day-map raster tiles for one zoom level.
 * The tiles are reference imagery only: we read their pixels to derive vector
 * masks and never ship or rehost them.
 */
import { Effect, FileSystem, Path, Schedule } from "effect"
import { HttpClient, HttpClientResponse } from "effect/http"
import { PipelineError } from "../build/errors.ts"

const TREE_API = "https://api.github.com/repos/rolux/gtadb.org/git/trees/main:maps/tiles/6/day"
const RAW = "https://raw.githubusercontent.com/rolux/gtadb.org/main/maps/tiles/6/day"

export const tileCacheDir = new URL("../../.cache/tiles/day/", import.meta.url).pathname

export interface TileRef {
  readonly row: number
  readonly col: number
  readonly file: string
}

const retry = Effect.retry({ schedule: Schedule.exponential("500 millis"), times: 3 })

/** Tile names look like `3,10,12.jpg` = `{z},{row},{col}.jpg`. Anything else is ignored. */
const parseTileName = (z: number, name: string): Omit<TileRef, "file"> | undefined => {
  const match = /^(\d+),(\d+),(\d+)\.jpg$/.exec(name)
  if (!match || Number(match[1]) !== z) return undefined
  const row = Number(match[2])
  const col = Number(match[3])
  const span = 4 * 2 ** z
  return row < span && col < span ? { row, col } : undefined
}

const isJpeg = (bytes: Uint8Array) => bytes.length > 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff

/** Lists the tiles that exist at zoom `z` (missing tiles are open sea), cached as index.json. */
const listTiles = Effect.fn("listTiles")(function*(z: number) {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const dir = path.join(tileCacheDir, String(z))
  const indexFile = path.join(dir, "index.json")
  yield* fs.makeDirectory(dir, { recursive: true })
  const names: ReadonlyArray<string> = (yield* fs.exists(indexFile))
    ? JSON.parse(yield* fs.readFileString(indexFile)) as Array<string>
    : yield* HttpClient.get(`${TREE_API}/${z}`, { headers: { accept: "application/vnd.github+json" } }).pipe(
      Effect.flatMap(HttpClientResponse.filterStatusOk),
      Effect.flatMap((r) => r.json),
      retry,
      Effect.map((body) => {
        const tree = (body as { tree?: unknown }).tree
        if (!Array.isArray(tree)) throw new Error("unexpected tile tree listing")
        return tree.flatMap((entry: unknown) => {
          const p = (entry as { path?: unknown }).path
          return typeof p === "string" ? [p] : []
        })
      }),
      Effect.tap((list) => fs.writeFileString(indexFile, JSON.stringify(list)))
    )
  return names.flatMap((name) => {
    const ref = parseTileName(z, name)
    return ref ? [{ ...ref, file: path.join(dir, `${ref.row},${ref.col}.jpg`) }] : []
  })
})

/** Ensures every listed tile at zoom `z` is cached locally; returns the refs. */
export const fetchTiles = Effect.fn("fetchTiles")(function*(z: number) {
  const fs = yield* FileSystem.FileSystem
  const tiles = yield* listTiles(z)
  let fetched = 0
  yield* Effect.forEach(
    tiles,
    (tile) =>
      Effect.gen(function*() {
        if (yield* fs.exists(tile.file)) return
        const bytes = yield* HttpClient.get(`${RAW}/${z}/${z},${tile.row},${tile.col}.jpg`).pipe(
          Effect.flatMap(HttpClientResponse.filterStatusOk),
          Effect.flatMap((r) => r.arrayBuffer),
          retry
        )
        const data = new Uint8Array(bytes)
        if (!isJpeg(data) || data.length > 2_000_000) {
          return yield* new PipelineError({ message: `tile ${tile.row},${tile.col} is not a plausible JPEG` })
        }
        yield* fs.writeFile(tile.file, data)
        fetched++
      }),
    { concurrency: 8, discard: true }
  )
  return { tiles, fetched }
})
