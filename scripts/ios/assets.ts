/**
 * Renders the iOS app's images from our own art into its asset catalog
 * (ios/LeonidaAtlas/Resources/Assets.xcassets): the app icon and launch mark
 * from the vector logo (`src/web/brand.ts`), and the landing's hero from the
 * render of our 3D world (`src/web/hero`). Run by hand when either changes:
 * `bun scripts/ios/assets.ts`. Uses sharp, as `src/web/brand-icons.ts` does.
 */
import { mkdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { INK, markSvg, SODIUM } from "../../src/web/brand.ts"

const { default: sharp } = await import("sharp")
const root = new URL("../../", import.meta.url).pathname
const catalog = join(root, "ios/LeonidaAtlas/Resources/Assets.xcassets")

const set = (name: string, contents: unknown) => {
  const dir = join(catalog, name)
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, "Contents.json"), `${JSON.stringify(contents, null, 2)}\n`)
  return dir
}
const info = { author: "xcode", version: 1 }
const rgb = (hex: string) => {
  const n = Number.parseInt(hex.slice(1), 16)
  const c = (v: number) => (v / 255).toFixed(3)
  return { "color-space": "srgb", components: { red: c(n >> 16), green: c((n >> 8) & 255), blue: c(n & 255), alpha: "1.000" } }
}

set("", { info })

// The icon: the mark on ink, full bleed (iOS rounds the corners).
const icon = set("AppIcon.appiconset", {
  images: [{ filename: "AppIcon.png", idiom: "universal", platform: "ios", size: "1024x1024" }],
  info
})
await sharp(Buffer.from(markSvg(1024, { inset: 0.22 }))).flatten({ background: INK }).png({ compressionLevel: 9 }).toFile(join(icon, "AppIcon.png"))

// The launch screen: the mark alone, centred on ink.
const launch = set("LaunchMark.imageset", {
  images: [1, 2, 3].map((scale) => ({ filename: `LaunchMark@${scale}x.png`, idiom: "universal", scale: `${scale}x` })),
  info
})
for (const scale of [1, 2, 3]) {
  const px = 96 * scale
  const svg = markSvg(px, { inset: 0.08, glow: false }).replace(/<rect[^>]*\/>/, "")
  await sharp(Buffer.from(svg)).png({ compressionLevel: 9 }).toFile(join(launch, `LaunchMark@${scale}x.png`))
}
set("LaunchBackground.colorset", { colors: [{ color: rgb(INK), idiom: "universal" }], info })
set("AccentColor.colorset", { colors: [{ color: rgb(SODIUM), idiom: "universal" }], info })

// The landing's hero: our own render of Vice City at golden hour.
const hero = set("Hero.imageset", { images: [{ filename: "Hero.jpg", idiom: "universal" }], info })
await sharp(join(root, "src/web/hero/tall-780.webp")).jpeg({ quality: 86, mozjpeg: true }).toFile(join(hero, "Hero.jpg"))

console.log(`ios assets: icon, launch mark and hero in ${catalog}`)
