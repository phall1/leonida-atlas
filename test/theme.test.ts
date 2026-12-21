/**
 * The theme contract (src/theme): every theme file decodes against the
 * schema, every category's tone exists in every theme, text and the signal
 * reach WCAG AA in every theme, and the default (night) is the look the
 * site had before themes, value for value.
 */
import { describe, expect, test } from "bun:test"
import { readdirSync, readFileSync } from "node:fs"
import { runInNewContext } from "node:vm"
import { TONES } from "../src/domain/Atlas.ts"
import { contrast, flatten } from "../src/theme/color.ts"
import { cssVars, pageTheme, themeBootScript, themeCss } from "../src/theme/css.ts"
import { loadThemes } from "../src/theme/load.ts"
import { DEFAULT_THEME, decodeTheme } from "../src/theme/Theme.ts"
import { mapStyle } from "../src/web/mapStyle.ts"
import { generate as generateSwift } from "../scripts/ios/theme.ts"

const themes = loadThemes()
const atlas = JSON.parse(readFileSync(new URL("../data/atlas.json", import.meta.url), "utf8")) as {
  readonly layers: ReadonlyArray<{ readonly id: string; readonly tone: string; readonly color: string }>
  readonly categories: ReadonlyArray<{ readonly id: string; readonly layer: string; readonly tone: string; readonly color: string }>
}

const AA = 4.5
/** Large text and graphics (WCAG 1.4.11): the signal on the map is a line and a dot. */
const AA_GRAPHIC = 3

describe("themes", () => {
  test("there is a default and at least a light one", () => {
    expect(themes[0]!.id).toBe(DEFAULT_THEME)
    expect(themes.some((t) => t.scheme === "light")).toBe(true)
    expect(themes.map((t) => t.id).sort()).toEqual(["contrast", "day", "night"])
  })

  test("every file is a valid theme named for its id", () => {
    const dir = new URL("../crates/atlas-theme/themes/", import.meta.url)
    for (const file of readdirSync(dir).filter((f) => f.endsWith(".json"))) {
      const theme = decodeTheme(JSON.parse(readFileSync(new URL(file, dir), "utf8")))
      expect(file).toBe(`${theme.id}.json`)
    }
  })

  test("an invalid colour does not decode", () => {
    const night = JSON.parse(readFileSync(new URL("../crates/atlas-theme/themes/night.json", import.meta.url), "utf8"))
    expect(() => decodeTheme({ ...night, ui: { ...night.ui, text: "papayawhip" } })).toThrow()
  })

  test("every category's tone exists in every theme", () => {
    const used = new Set([...atlas.layers.map((l) => l.tone), ...atlas.categories.map((c) => c.tone)])
    expect(used.size).toBeGreaterThan(0)
    for (const tone of used) expect(TONES as ReadonlyArray<string>).toContain(tone)
    for (const theme of themes) for (const tone of used) expect(theme.tones[tone as keyof typeof theme.tones]).toBeString()
  })

  test("the API's colour is the tone in the default theme", () => {
    const night = themes[0]!
    for (const item of [...atlas.layers, ...atlas.categories]) {
      expect(item.color.toLowerCase()).toBe(night.tones[item.tone as keyof typeof night.tones].toLowerCase())
    }
  })
})

describe("contrast (WCAG AA)", () => {
  for (const theme of themes) {
    const { ui, map } = theme
    const surfaces = { page: ui.page, sheet: ui.sheet, raised: ui.raised }
    const check = (fg: string, bg: string, min: number, what: string) => {
      const ratio = contrast(fg, bg)
      if (ratio < min) throw new Error(`${theme.id}: ${what} is ${ratio.toFixed(2)}:1, needs ${min}:1`)
    }

    test(`${theme.id}: text tiers on every surface`, () => {
      for (const [name, bg] of Object.entries(surfaces)) {
        for (const tier of ["textStrong", "text", "text2", "text3", "textSoft", "muted"] as const) check(ui[tier], bg, AA, `${tier} on ${name}`)
      }
      check(ui.subtle, ui.page, AA, "subtle on page")
      check(ui.subtle, ui.sheet, AA, "subtle on sheet")
    })

    test(`${theme.id}: map labels on land and on water`, () => {
      for (const [name, label] of Object.entries(map.labels)) {
        // A label sits on its halo, which sits on the map: judge it against the halo over each ground.
        for (const [ground, bg] of Object.entries({ land: map.land, water: map.water })) {
          check(label.color, flatten(label.halo, bg), AA, `${name} label on ${ground}`)
        }
      }
    })

    test(`${theme.id}: the signal`, () => {
      check(ui.signal, ui.page, AA, "signal on page")
      check(ui.signal, ui.sheet, AA, "signal on sheet")
      check(ui.onSignal, ui.signal, AA, "text on the signal")
      check(ui.signal, map.land, AA_GRAPHIC, "signal on land")
      check(ui.signal, map.water, AA_GRAPHIC, "signal on water")
    })

    test(`${theme.id}: tones read as category text on the sheet`, () => {
      for (const [tone, color] of Object.entries(theme.tones)) check(color, ui.sheet, AA_GRAPHIC, `tone ${tone} on sheet`)
    })
  }
})

describe("night is the look before themes", () => {
  const night = themes[0]!
  const vars = Object.fromEntries(cssVars(night))

  test("the page tokens", () => {
    expect(vars).toMatchObject({
      "--page": "#0b1311",
      "--sheet": "#121b18",
      "--raised": "#1b2622",
      "--text": "#f1eadc",
      "--muted": "#9ea89f",
      "--signal": "#ffae1a",
      "--on-signal": "#1a1204",
      "--tone-brass": "#c4ab7c",
      "--map-water": "#0a1416",
      "--map-land": "#1a211d",
      "--map-road": "#c79a5b"
    })
  })

  test("the map style", () => {
    const style = mapStyle(pageTheme(night))
    expect([style.water, style.land, style.cover]).toEqual(["#0a1416", "#1a211d", { urban: "#212a26", vegetation: "#162619", sand: "#3a3527", wetland: "#13282a" }])
    const lines = style.lines
    expect([lines.coast!.color, lines.path!.color, lines.track!.color, lines.minor!.color, lines.major!.color]).toEqual(["#3f6f6a", "#313d38", "#454534", "#3e4a45", "#a88450"])
    expect([lines.minor!.casing!.color, lines.major!.casing!.color, lines.major!.glow!.alpha]).toEqual(["#11171f", "#0d1218", 0.07])
    expect(style.route).toEqual({ color: "#ffae1a", casing: "#05090c" })
  })
})

test("the iOS palettes are generated from the current theme files", () => {
  const swift = readFileSync(new URL("../ios/LeonidaAtlas/Sources/App/Theme+Generated.swift", import.meta.url), "utf8")
  expect(swift).toBe(generateSwift())
})

describe("applying a theme", () => {
  test("the default is :root; the others are only their differences", () => {
    const css = themeCss(themes)
    expect(css.startsWith(":root{color-scheme:dark;")).toBe(true)
    for (const theme of themes.slice(1)) expect(css).toContain(`:root[data-theme="${theme.id}"]{color-scheme:${theme.scheme};`)
    expect(css).not.toContain(`[data-theme="${DEFAULT_THEME}"]`)
  })

  test("the boot script picks a theme before the first paint", () => {
    const script = themeBootScript(themes)
    const html = script.replace(/^<script>|<\/script>$/g, "")
    const run = (search: string, saved: string | null, light: boolean) => {
      const store = new Map(saved ? [["leonida-atlas:theme", saved]] : [])
      const root = { dataset: {} as Record<string, string>, setAttribute: (_: string, v: string) => void (root.dataset.theme = v) }
      const metas: Record<string, string> = {}
      const env = {
        location: { search },
        localStorage: { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) },
        matchMedia: (q: string) => ({ matches: light && q.includes("light") }),
        document: {
          documentElement: root,
          querySelector: (sel: string) => ({ setAttribute: (_: string, v: string) => void (metas[sel] = v) })
        }
      }
      runInNewContext(html, { ...env, URLSearchParams })
      return { theme: root.dataset.theme, saved: store.get("leonida-atlas:theme") }
    }
    expect(run("", null, false).theme).toBe("night")
    expect(run("", null, true).theme).toBe("day")
    expect(run("", "contrast", true).theme).toBe("contrast")
    expect(run("?theme=day", "contrast", false)).toEqual({ theme: "day", saved: "day" })
    expect(run("?theme=nope", null, false).theme).toBe("night")
  })
})
