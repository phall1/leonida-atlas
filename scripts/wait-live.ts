/**
 * After a deploy, waits until the live store serves the data version that was
 * just built. The old Durable Object instance can keep serving (old code, old
 * data) for a few minutes while long-lived connections drain, so a plain health
 * check passes too early.
 */
const SITE = process.env.ATLAS_URL ?? "https://gta.phall.io"
const want = ((await Bun.file("public/data/atlas-version.json").json()) as { builtAt: string }).builtAt
const deadline = Date.now() + 10 * 60_000
for (;;) {
  const live = await fetch(`${SITE}/api/overview?fresh=${Date.now()}`)
    .then((r) => r.json() as Promise<{ builtAt?: string }>)
    .catch(() => ({ builtAt: undefined }))
  if (live.builtAt === want) {
    console.log(`live: store serves ${want}`)
    break
  }
  if (Date.now() > deadline) {
    console.error(`store still serves ${live.builtAt ?? "nothing"}, expected ${want}`)
    process.exit(1)
  }
  await Bun.sleep(10_000)
}

export {}
