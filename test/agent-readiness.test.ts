import { expect, test } from "bun:test"
import { checkAgentReadiness } from "../scripts/check-agent-readiness.ts"
import { startApp } from "./harness.ts"

test("agent discovery and negotiated entity representations pass through the local router", async () => {
  const app = await startApp()
  try {
    expect(await checkAgentReadiness((request) => app.handler(request))).toBeGreaterThan(0)
  } finally {
    await app.dispose()
  }
}, 180_000)

test("a 200 SPA fallback is a failure, including when labelled Markdown", async () => {
  const result = checkAgentReadiness(async (request) =>
    new Response("<html>SPA</html>", { headers: { "content-type": request.headers.get("accept")!, vary: "Accept" } }))
  const error: unknown = await result.catch((cause: unknown) => cause)
  expect(String(error)).toContain("/vehicles/thrax (text/markdown): missing Canonical:")
})

test("the discovery index must describe the exact deployed skill", async () => {
  const app = await startApp()
  try {
    const error: unknown = await checkAgentReadiness(async (request) => {
      const response = await app.handler(request)
      if (!request.url.endsWith("/SKILL.md")) return response
      return new Response(`${await response.text()}\n`, { headers: response.headers })
    }).catch((cause: unknown) => cause)
    expect(String(error)).toContain("skill digest mismatch")
  } finally {
    await app.dispose()
  }
})
