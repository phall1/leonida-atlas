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
