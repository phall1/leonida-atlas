import assert from "node:assert/strict"
import { createHash } from "node:crypto"
import type * as Discovery from "../src/server/Discovery.ts"

const site = "https://gta.phall.io"
const entity = "/vehicles/thrax"
const skill = "/.well-known/agent-skills/leonida-atlas/SKILL.md"
const card = "/.well-known/mcp/server-card.json"
const agent = "/.well-known/agent-card.json"
const skillIndex = "/.well-known/agent-skills/index.json"
const maxBytes = 2 * 1024 * 1024

type Check = (body: string, headers: Headers) => void
type Probe = readonly [path: string, mime: string, check: Check]
const includes = (...markers: string[]): Check => (body) => {
  for (const marker of markers) assert.ok(body.includes(marker), `missing ${marker}`)
}
const json = <T>(check: (doc: T) => void): Check => (body) => check(JSON.parse(body) as T)
const negotiated = (content: Check): Check => (body, headers) => {
  assert.match(headers.get("vary") ?? "", /(?:^|,\s*)accept(?:\s*,|$)/i)
  content(body, headers)
}

const probes: readonly Probe[] = [
  ["/robots.txt", "text/plain", includes("User-agent: *", `Sitemap: ${site}/sitemap.xml`)],
  ["/llms.txt", "text/plain", includes("# Leonida Atlas", `${site}/mcp`, `${site}/openapi.json`, "unknown")],
  ["/llms-full.txt", "text/plain", includes("# Full reference", `${site}${entity}`)],
  ["/sitemap.xml", "application/xml", includes("<sitemapindex", `<loc>${site}/sitemaps/entities.xml</loc>`)],
  ["/sitemaps/entities.xml", "application/xml", includes("<urlset", `<loc>${site}${entity}</loc>`)],
  ["/openapi.json", "application/json", json<{ openapi: string; paths: Record<string, { get?: object }> }>((doc) => {
    assert.match(doc.openapi, /^3\./)
    assert.ok(doc.paths["/api/entities/{id}"]?.get, "missing entity lookup")
  })],
  ["/.well-known/api-catalog", "application/linkset+json", json<ReturnType<typeof Discovery.apiCatalog>>((doc) => {
    assert.ok(doc.linkset.some((entry) => entry.anchor === `${site}/api` && entry["service-desc"].some((link) => link.href === `${site}/openapi.json`)), "missing API description link")
  })],
  ["/.well-known/mcp.json", "application/json", json<ReturnType<typeof Discovery.mcpManifest>>((doc) => {
    assert.equal(doc.url, `${site}/mcp`)
    assert.equal(doc.serverCard, `${site}${card}`)
  })],
  [card, "application/json", json<ReturnType<typeof Discovery.serverCard>>((doc) => {
    assert.equal(doc.transport.endpoint, `${site}/mcp`)
    assert.equal(doc.transport.type, "streamable-http")
    assert.ok(doc.tools.some((tool) => tool.name === "get_entity"), "missing get_entity tool")
  })],
  [agent, "application/json", json<ReturnType<typeof Discovery.agentCard>>((doc) => {
    assert.equal(doc.url, `${site}/a2a`)
    assert.ok(doc.skills.some((entry) => entry.id === "search-atlas"), "missing search skill")
  })],
  ["/.well-known/ai-catalog.json", "application/json", json<ReturnType<typeof Discovery.aiCatalog>>((doc) => {
    for (const path of [card, agent, "/openapi.json", skill]) {
      assert.ok(doc.entries.some((entry) => entry.url === `${site}${path}`), `missing catalog link ${path}`)
    }
  })],
  [skillIndex, "application/json", includes(skill)],
  [skill, "text/markdown", includes("name: leonida-atlas", "/api/entities", "unknown")],
  ["/.well-known/search?q=thrax", "text/markdown", includes("# Search results", `${site}${entity}`)],
  [entity, "text/html", negotiated(includes(`<link rel="canonical" href="${site}${entity}">`, "<h1>", "Thrax"))],
  [entity, "text/markdown", negotiated(includes(`Canonical: ${site}${entity}`, "Thrax", "## Facts"))],
  [`${entity}.md`, "text/markdown", includes(`Canonical: ${site}${entity}`, "## Facts")]
]

async function readBounded(response: Response) {
  assert.ok(response.body, "empty response")
  const reader = response.body.getReader()
  const decoder = new TextDecoder()
  let text = ""
  let size = 0
  for (;;) {
    const chunk = await reader.read()
    if (chunk.done) return text + decoder.decode()
    size += chunk.value.byteLength
    if (size > maxBytes) {
      await reader.cancel()
      throw new Error(`body exceeds ${maxBytes} bytes`)
    }
    text += decoder.decode(chunk.value, { stream: true })
  }
}

/** Fixed GETs only. Never follow a redirect or fetch a URL supplied by a document. */
export async function checkAgentReadiness(send: (request: Request) => Promise<Response> = fetch) {
  const deadline = AbortSignal.timeout(60_000)
  const failures: string[] = []
  let advertisedDigest: string | undefined
  for (const [path, mime, check] of probes) {
    try {
      deadline.throwIfAborted()
      const response = await send(new Request(`${site}${path}`, {
        headers: { accept: mime },
        redirect: "error",
        signal: AbortSignal.any([deadline, AbortSignal.timeout(10_000)])
      }))
      try {
        assert.equal(response.status, 200)
        assert.equal(response.headers.get("content-type")?.split(";")[0]?.trim(), mime)
        const body = await readBounded(response)
        check(body, response.headers)
        if (path === skillIndex) {
          const index = JSON.parse(body) as Awaited<ReturnType<typeof Discovery.agentSkills>>
          advertisedDigest = index.skills.find((entry) => entry.url === skill)?.digest
          assert.match(advertisedDigest ?? "", /^sha256:[0-9a-f]{64}$/)
        }
        if (path === skill) {
          assert.equal(`sha256:${createHash("sha256").update(body).digest("hex")}`, advertisedDigest, "skill digest mismatch")
        }
      } finally {
        if (!response.bodyUsed) await response.body?.cancel()
      }
    } catch (error) {
      failures.push(`${path} (${mime}): ${error instanceof Error ? error.message : String(error)}`)
    }
  }
  if (failures.length) throw new Error(failures.join("\n"))
  return probes.length
}

if (import.meta.main) {
  console.log(`${await checkAgentReadiness()} agent readiness probes passed: ${site}`)
}
