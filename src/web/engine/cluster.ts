/**
 * Groups screen points that sit closer than `radius`, greedily in their
 * order (the first, most important, point seeds the first group). Each
 * group's centre is the mean of its members. Pure, so it is tested alone.
 */
export type Cluster = { readonly members: Array<number>; x: number; y: number }

export const cluster = (xs: ArrayLike<number>, ys: ArrayLike<number>, radius: number): Array<Cluster> => {
  const out: Array<Cluster> = []
  const cells = new Map<number, Array<number>>()
  const key = (cx: number, cy: number) => (cx + 32768) * 65536 + (cy + 32768)
  for (let i = 0; i < xs.length; i++) {
    const x = xs[i]!, y = ys[i]!
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue
    const cx = Math.floor(x / radius), cy = Math.floor(y / radius)
    let joined: Cluster | null = null
    for (let dx = -1; dx <= 1 && !joined; dx++) {
      for (let dy = -1; dy <= 1 && !joined; dy++) {
        for (const c of cells.get(key(cx + dx, cy + dy)) ?? []) {
          const seed = out[c]!
          const sx = xs[seed.members[0]!]!, sy = ys[seed.members[0]!]!
          if (Math.hypot(sx - x, sy - y) < radius) {
            joined = seed
            break
          }
        }
      }
    }
    if (joined) {
      const n = joined.members.push(i)
      joined.x += (x - joined.x) / n
      joined.y += (y - joined.y) / n
      continue
    }
    const k = key(cx, cy)
    const list = cells.get(k)
    if (list) list.push(out.length)
    else cells.set(k, [out.length])
    out.push({ members: [i], x, y })
  }
  return out
}
