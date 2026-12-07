/**
 * Renders the app icons and iOS launch screens from `brand.ts` into
 * public/icons. Run by hand when the mark changes: `bun src/web/brand-icons.ts`.
 * Uses sharp (librsvg), which the toolchain already installs.
 */
import { markSvg, SPLASHES, splashName, splashSvg } from "./brand.ts"

if (import.meta.main) {
  const { default: sharp } = await import("sharp")
  const out = new URL("../../public", import.meta.url).pathname
  const png = (svg: string, path: string) => sharp(Buffer.from(svg)).png({ compressionLevel: 9, palette: false }).toFile(`${out}${path}`)
  await png(markSvg(192), "/icons/icon-192.png")
  await png(markSvg(512), "/icons/icon-512.png")
  await png(markSvg(512, { inset: 0.3 }), "/icons/maskable-512.png")
  await png(markSvg(180, { inset: 0.22 }), "/icons/apple-touch-icon.png")
  await Bun.write(`${out}/icons/icon.svg`, markSvg(64, { radius: 14, inset: 0.16, glow: false }))
  for (const s of SPLASHES) await png(splashSvg(s.w * s.dpr, s.h * s.dpr), splashName(s))
  console.log(`icons and ${SPLASHES.length} launch screens in public/icons`)
}
