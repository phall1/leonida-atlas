import tailwindcss from "@tailwindcss/vite"
import { defineConfig } from "vite"

export default defineConfig({
  plugins: [tailwindcss()],
  server: { proxy: { "/api": "http://localhost:8791", "/mcp": "http://localhost:8791", "/llms.txt": "http://localhost:8791" } }
})
