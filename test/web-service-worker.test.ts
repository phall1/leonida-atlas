import { expect, test } from "bun:test"
import { serviceWorkerSource, swRoute } from "../src/web/serviceWorker.ts"

test("the worker never answers what agents and crawlers read", () => {
  const agentPaths = [
    "/mcp",
    "/.well-known/mcp.json",
    "/.well-known/api-catalog",
    "/llms.txt",
    "/llms-full.txt",
    "/openapi.json",
    "/sitemap.xml",
    "/robots.txt",
    "/api/docs",
    "/api/openapi.json",
    "/about",
    "/vehicles/thrax",
    "/places/some-place",
    "/3d/",
    "/lab/drift/"
  ]
  for (const path of agentPaths) {
    expect(swRoute(path, false)).toBeNull()
    expect(swRoute(path, true)).toBeNull()
  }
})

test("only the home page's navigation is served from the shell", () => {
  expect(swRoute("/", true)).toBe("page")
  expect(swRoute("/index.html", true)).toBeNull()
  expect(swRoute("/", false)).toBeNull()
})

test("hashed files are immutable, the app's reads are network-first", () => {
  expect(swRoute("/assets/boot-abc.js", false)).toBe("immutable")
  expect(swRoute("/world/lo.abc.bin", false)).toBe("immutable")
  expect(swRoute("/manifest.webmanifest", false)).toBe("static")
  expect(swRoute("/icons/icon-192.png", false)).toBe("static")
  for (const path of ["/api/catalog", "/api/search", "/api/nearby", "/api/route", "/api/plan", "/api/entities", "/api/entities/vehicle:thrax", "/api/places/abc"]) {
    expect(swRoute(path, false)).toBe("api")
  }
  expect(swRoute("/api/places/abc/extra", false)).toBeNull()
})

test("the generated worker is self-contained JavaScript", () => {
  const source = serviceWorkerSource({ version: "test", shell: ["/"], world: [], warm: [] })
  expect(source).toContain("atlas-shell-")
  // Parses as a script.
  expect(() => new Bun.Transpiler({ loader: "js" }).transformSync(source)).not.toThrow()
})
