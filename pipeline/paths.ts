/**
 * Where the pipeline reads and writes, as absolute paths (no trailing slash),
 * so a script runs the same from any directory. Every output lands in `data/`;
 * the Rust crates start there.
 */
import { fileURLToPath } from "node:url"

const at = (relative: string) => fileURLToPath(new URL(`../${relative}`, import.meta.url)).replace(/\/$/, "")

/** The repository root. */
export const ROOT = at("")
/** Fetched upstream sources and tile caches (gitignored). */
export const CACHE = at(".cache")
/** Everything the pipeline produces, and the curated inputs it reads. */
export const DATA = at("data")
/** The compiled dataset (`build-data.ts`). */
export const ATLAS_JSON = at("data/atlas.json")
/** The 2D basemap GeoJSON and its meta.json (`build-basemap.ts`). */
export const BASEMAP = at("data/basemap")
/** The 2D map's binary packs and their meta.json (`build-world.ts`). */
export const MAP_PACKS = at("data/world/map")
/** The 3D world's streaming tiles and manifest (`world/build.ts`); gitignored. */
export const WORLD_3D = at("data/world/3d")
/** The recorded building footprints, and their height evidence in `heights/`. */
export const BUILDINGS = at("data/buildings")
