/** How the 3D world's building card words a height, by how it is known. Pure, so it is tested without a renderer. */
import { HeightKind } from "./format.ts"

/** What the card says about a building's height, by how it is known (`HeightKind`). */
export const heightText = (height: number, kind: number) => {
  const m = height >= 20 ? Math.round(height) : Math.round(height * 10) / 10
  switch (kind) {
    case HeightKind.recorded:
      return `${m} m tall, as recorded with its footprint.`
    case HeightKind.measured:
      return `${m} m to the roof, measured in game: a rooftop point triangulated from two views (gtamaplib).`
    case HeightKind.counterpart:
      return `About ${m} m: the height of the real building it is modelled on (gtadb's pairing; © OpenStreetMap contributors). An estimate.`
    case HeightKind.places:
      return `At least ${m} m: a place is recorded that high inside it.`
    default:
      return "Height unknown: no source records it, so it stands one storey, the least any building is."
  }
}

const KIND_STATUS: Record<number, string> = {
  [HeightKind.recorded]: "recorded",
  [HeightKind.measured]: "community-reported",
  [HeightKind.counterpart]: "estimated",
  [HeightKind.places]: "lower bound",
  [HeightKind.unknown]: "unknown"
}

/** The status shown with a height. */
export const heightStatus = (kind: number) => KIND_STATUS[kind] ?? "unknown"
