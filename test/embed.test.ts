import { expect, test } from "bun:test"
import { decodeCommand, placeRef } from "../src/embed/protocol.ts"

/** The examples the iOS tests read too (ios/LeonidaAtlasTests/BridgeTests.swift). */
const fixture = (await Bun.file(new URL("../ios/LeonidaAtlasTests/Fixtures/bridge.json", import.meta.url)).json()) as {
  readonly commands: ReadonlyArray<Record<string, unknown>>
  readonly events: ReadonlyArray<Record<string, unknown>>
  readonly malformed: ReadonlyArray<unknown>
}

test("every command the app sends decodes to itself", () => {
  for (const command of fixture.commands) {
    expect(decodeCommand(command)).toEqual(command as never)
    expect(decodeCommand(JSON.stringify(command))).toEqual(command as never)
  }
})

test("every command type has an example", () => {
  const types = new Set(fixture.commands.map((c) => c.type))
  for (const type of ["flyTo", "fit", "reset", "setMarkers", "setRoute", "setFound", "setLayers", "setSelected", "setDim", "setMe", "tilt", "setInsets", "setTheme"]) {
    expect(types.has(type)).toBe(true)
  }
})

test("malformed commands are refused, not half-applied", () => {
  for (const bad of fixture.malformed) expect(decodeCommand(bad)).toBeNull()
})

test("place references drop the place: prefix and round to the metre", () => {
  const hit = { name: "Cocaine Flamingo", category: "cocaine-flamingos", categoryName: "Cocaine Flamingos", layer: "collectibles", color: "#f5b942", x: -3854.94, y: 1346.3 }
  const event = fixture.events.find((e) => e.type === "tapPlace")!
  expect(placeRef(hit, "place:gtavimap:flamingo_045")).toEqual(event.place as never)
})
