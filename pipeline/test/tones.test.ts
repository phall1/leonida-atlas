import { describe, expect, test } from "bun:test"
import { existsSync, readdirSync } from "node:fs"
import { join } from "node:path"
import { DEFAULT_THEME, DEFAULT_TONES } from "../domain/tones.ts"
import { ROOT } from "../paths.ts"

/** Every `<default>.json` theme file in the repository (the web app's, or the Rust theme crate's). */
const themeFiles = (dir: string): Array<string> => {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((file) => file.endsWith(`themes/${DEFAULT_THEME}.json`) || file === `${DEFAULT_THEME}.json`)
    .map((file) => join(dir, file))
}

const files = [...themeFiles(join(ROOT, "src/theme/themes")), ...themeFiles(join(ROOT, "crates/atlas-theme"))]

describe("default tones", () => {
  test.skipIf(files.length === 0).each(files)("match %s", async (file) => {
    const theme = (await Bun.file(file).json()) as { tones: Record<string, string> }
    expect(theme.tones).toEqual({ ...DEFAULT_TONES })
  })
})
