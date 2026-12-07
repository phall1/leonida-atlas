import { defineConfig, mergeConfig } from "vite"
import production from "../../../vite.config.ts"

// The Worker mounts /api/v1; the local Bun server mounts the same contract at /api.
const proxy = {
  "/api": {
    target: `http://localhost:${process.env.DRIFT_ATLAS_PORT ?? "8916"}`,
    rewrite: (path: string) => path.replace(/^\/api\/v1(?=\/)/, "/api")
  }
}

export default defineConfig(mergeConfig(production, {
  server: { proxy },
  preview: { proxy }
}))
