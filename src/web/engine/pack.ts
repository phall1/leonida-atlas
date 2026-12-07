/**
 * Reads a world pack written by `scripts/build-world.ts`: a JSON header and
 * typed-array sections, delta-decoded in place.
 */
type SectionInfo = { readonly offset: number; readonly length: number; readonly type: string; readonly delta?: number }
type Typed = Int16Array | Uint16Array | Uint32Array | Uint8Array

const constructors: Record<string, { new (buffer: ArrayBuffer, offset: number, length: number): Typed }> = {
  Int16Array,
  Uint16Array,
  Uint32Array,
  Uint8Array
}

export type Pack = {
  readonly header: Record<string, unknown> & { readonly sections: Record<string, SectionInfo> }
  readonly int16: (name: string) => Int16Array
  readonly uint16: (name: string) => Uint16Array
  readonly indices: (name: string) => Uint16Array | Uint32Array
  readonly bytes: (name: string) => Uint8Array
  readonly has: (name: string) => boolean
}

export const parsePack = (buffer: ArrayBuffer): Pack => {
  const headerLength = new DataView(buffer).getUint32(0, true)
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, headerLength))) as Pack["header"]
  const base = 4 + headerLength
  const cache = new Map<string, Typed>()
  const section = (name: string): Typed => {
    const hit = cache.get(name)
    if (hit) return hit
    const info = header.sections[name]
    if (!info) throw new Error(`world pack has no section ${name}`)
    const view = new constructors[info.type]!(buffer, base + info.offset, info.length)
    if (info.delta) for (let i = info.delta; i < view.length; i++) view[i] = view[i]! + view[i - info.delta]!
    cache.set(name, view)
    return view
  }
  return {
    header,
    int16: (name) => section(name) as Int16Array,
    uint16: (name) => section(name) as Uint16Array,
    indices: (name) => section(name) as Uint16Array | Uint32Array,
    bytes: (name) => section(name) as Uint8Array,
    has: (name) => name in header.sections
  }
}

export const loadPack = async (url: string): Promise<Pack> => {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`)
  return parsePack(await response.arrayBuffer())
}
