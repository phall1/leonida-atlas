const rows = (text: string, header: string) => {
  const [actual, ...lines] = text.trimEnd().split(/\r?\n/)
  if (actual !== header) throw new Error(`Unexpected NotHGM table header: ${actual}`)
  return lines.map((line) => line.split("\t"))
}

interface ModelLabel {
  readonly model: string
  readonly name: string
  readonly make: string
}

export const parseModelLabels = (text: string) => {
  const labels = new Map<string, ModelLabel>()
  for (const [hash, model, name = "", make = ""] of rows(text, "model_hash\tmodel\tdisplay_name\tmake")) {
    if (!hash || !/^[0-9a-f]{8}$/.test(hash) || !model || labels.has(hash)) throw new Error(`Invalid or duplicate NotHGM vehicle hash: ${hash}`)
    labels.set(hash, { model, name, make })
  }
  return labels
}

export const parseGangCompletion = (text: string) => {
  const completion = new Map<string, { readonly name: string; readonly counts: boolean }>()
  for (const [hash, , gang, , name, value] of rows(text, "owner_hash\towner\tgang\tkind\tmap_name\tcounts_for_100\twhy_not\thint")) {
    if (!gang) continue
    if (!hash || !/^[0-9a-f]{8}$/.test(hash) || !name || (value !== "yes" && value !== "no") || completion.has(hash)) {
      throw new Error(`Invalid or duplicate NotHGM gang operation hash: ${hash}`)
    }
    completion.set(hash, { name, counts: value === "yes" })
  }
  return completion
}
