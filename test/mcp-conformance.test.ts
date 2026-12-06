import { afterAll, beforeAll, describe, expect, test } from "bun:test"
import type { serverCard } from "../src/server/Discovery.ts"
import { startApp } from "./harness.ts"

const endpoint = "http://atlas.test/mcp"
const modern = "2026-07-28"
const legacy = ["2025-11-25", "2025-06-18", "2025-03-26"] as const
const clientInfo = { name: "conformance-test", version: "1" }
let app: Awaited<ReturnType<typeof startApp>>

beforeAll(async () => {
  app = await startApp()
}, 60_000)
afterAll(async () => { await app?.dispose() })

const post = (body: object, headers: Record<string, string> = {}) =>
  app.handler(new Request(endpoint, {
    method: "POST",
    headers: { accept: "application/json, text/event-stream", "content-type": "application/json", ...headers },
    body: JSON.stringify({ jsonrpc: "2.0", ...body })
  }))

// https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http
const request = (id: string, method: string, params: { name?: string; arguments?: object } = {}, headers = {}) =>
  post({
    id, method, params: {
      ...params,
      _meta: {
        "io.modelcontextprotocol/protocolVersion": modern,
        "io.modelcontextprotocol/clientInfo": clientInfo,
        "io.modelcontextprotocol/clientCapabilities": {}
      }
    }
  }, {
    "mcp-protocol-version": modern, "mcp-method": method,
    ...(params.name ? { "mcp-name": params.name } : {}), ...headers
  })

// The atlas uses the single JSON response option of Streamable HTTP.
type ToolList = { tools: Array<{ name: string }> }
type CallResult = { isError?: boolean; content: Array<{ type: string; text: string }> }
const envelope = async <Result = unknown>(response: Response, id: string, status = 200) => {
  expect(response.status).toBe(status)
  expect(response.headers.get("content-type")?.split(";")[0]).toBe("application/json")
  const body = await response.json() as { result: Result; error: { code: number } }
  expect(body).toMatchObject({ jsonrpc: "2.0", id })
  expect("result" in body).toBe(!("error" in body))
  return body
}

describe("MCP Streamable HTTP", () => {
  test("stateless discovery and tool inventory agree with the public server card", async () => {
    const cardResponse = await app.handler(new Request("http://atlas.test/.well-known/mcp/server-card.json"))
    expect(cardResponse.status).toBe(200)
    const card = await cardResponse.json() as ReturnType<typeof serverCard>
    expect(card).toMatchObject({ protocolVersion: modern, transport: { type: "streamable-http" } })
    expect([modern, ...legacy].sort()).toEqual([...card.supportedProtocolVersions].sort())
    const response = await request("discover", "server/discover")
    expect(response.headers.has("mcp-session-id")).toBe(false)
    const { result } = await envelope<{ supportedVersions: string[] }>(response, "discover")
    expect(result).toMatchObject({
      resultType: "complete",
      _meta: { "io.modelcontextprotocol/serverInfo": { name: card.serverInfo.name, version: card.serverInfo.version } },
      capabilities: { tools: { listChanged: false } }
    })
    expect([...result.supportedVersions].sort()).toEqual([...card.supportedProtocolVersions].sort())
    const list = await envelope<ToolList>(await request("list", "tools/list"), "list")
    const names = (tools: Array<{ name: string }>) => tools.map(({ name }) => name).sort()
    expect(names(list.result.tools)).toContain("get_entity")
    expect(names(list.result.tools)).toEqual(names(card.tools))
    for (const tool of list.result.tools) {
      expect(tool).toMatchObject({
        inputSchema: { type: "object" },
        annotations: { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false }
      })
    }
  })

  test("tool execution distinguishes a successful lookup from an application error", async () => {
    const lookup = async (id: string) => {
      const response = await request(id, "tools/call", { name: "get_entity", arguments: { id } })
      return (await envelope<CallResult>(response, id)).result
    }
    const found = await lookup("vehicle:thrax")
    expect(found.isError ?? false).toBe(false)
    const text = found.content.find((item) => item.type === "text")
    if (!text) throw new Error("Missing text content in get_entity result")
    expect(JSON.parse(text.text)).toMatchObject({ entity: { id: "vehicle:thrax" } })
    const missing = await lookup("vehicle:conformance-test-missing")
    expect(missing).toMatchObject({ isError: true, content: [{ type: "text", text: expect.any(String) }] })
  })

  test("stateless transport distinguishes a header mismatch from an unsupported method", async () => {
    const mismatch = await request("headers", "tools/list", {}, { "mcp-method": "server/discover" })
    expect((await envelope(mismatch, "headers", 400)).error.code).toBe(-32020)
    const unknown = await request("unknown", "conformance/unknown")
    expect((await envelope(unknown, "unknown", 404)).error.code).toBe(-32601)
  })

  // https://modelcontextprotocol.io/specification/2025-11-25/basic/transports#session-management
  for (const version of legacy) {
    test(`${version}: initialize, acknowledge and use a session`, async () => {
      const init = await post({
        id: "init", method: "initialize", params: { protocolVersion: version, clientInfo, capabilities: {} }
      })
      expect((await envelope(init, "init")).result).toMatchObject({
        protocolVersion: version, serverInfo: { name: "leonida-atlas" }, capabilities: { tools: {} }
      })
      const session = init.headers.get("mcp-session-id")
      if (!session) throw new Error("Atlas did not issue a session ID")
      const headers: Record<string, string> = { "mcp-session-id": session }
      if (version !== "2025-03-26") headers["mcp-protocol-version"] = version
      const ack = await post({ method: "notifications/initialized" }, headers)
      expect(ack.status).toBe(202)
      expect(await ack.text()).toBe("")
      const list = await envelope<ToolList>(await post({ id: "list", method: "tools/list", params: {} }, headers), "list")
      expect(list.result.tools).toContainEqual(expect.objectContaining({ name: "get_entity" }))
      const lookup = await envelope<CallResult>(await post({
        id: "lookup", method: "tools/call", params: { name: "get_entity", arguments: { id: "chapter:3" } }
      }, headers), "lookup")
      expect(lookup.result.isError ?? false).toBe(false)
      const record = lookup.result.content.find((item) => item.type === "text")
      expect(JSON.parse(record!.text)).toMatchObject({ entity: { id: "chapter:3" } })
      const end = await app.handler(new Request(endpoint, { method: "DELETE", headers }))
      // Client-initiated termination is optional.
      if (end.ok) {
        const expired = await post({ id: "expired", method: "tools/list", params: {} }, headers)
        expect(expired.status).toBe(404)
      } else {
        expect(end.status).toBe(405)
      }
    })
  }
})
