import type { Expedition, PlaceDetail } from "./api.ts"
import { createFieldCard } from "./chart.ts"
import {
  distance,
  formatDistance,
  formatDuration,
  scoreRank,
  scoreRecord,
  shareGlyph,
  totalScore,
  type StoredRun
} from "./model.ts"

const byId = <T extends Element = HTMLElement>(id: string): T => {
  const element = document.getElementById(id)
  if (!element) throw new Error(`DRIFT shell is missing #${id}`)
  return element as unknown as T
}

export const ui = {
  seedValue: byId("seed-value"),
  frequencyNote: byId("frequency-note"),
  chartReadout: byId("chart-readout"),
  chartLoading: byId("chart-loading"),
  chart: byId<HTMLCanvasElement>("chart"),
  fitButton: byId<HTMLButtonElement>("fit-button"),
  routeStrip: byId<HTMLOListElement>("route-strip"),
  receiver: byId("receiver"),
  liveScore: byId("live-score"),
  loadingState: byId("loading-state"),
  playState: byId("play-state"),
  solvedState: byId("solved-state"),
  completeState: byId("complete-state"),
  errorState: byId("error-state"),
  errorMessage: byId("error-message"),
  signalNumber: byId("signal-number"),
  signalCategory: byId("signal-category"),
  wavePath: byId<SVGPathElement>("wave-path"),
  waveHz: byId("wave-hz"),
  cipherTitle: byId("cipher-title"),
  cipherText: byId("cipher-text"),
  cipherInstruction: byId("cipher-instruction"),
  tuner: byId("tuner"),
  tuneRange: byId<HTMLInputElement>("tune-range"),
  tuneValue: byId<HTMLOutputElement>("tune-value"),
  listenButton: byId<HTMLButtonElement>("listen-button"),
  hintBox: byId("hint-box"),
  areaHint: byId("area-hint"),
  areaHintText: byId("area-hint-text"),
  fragmentHint: byId("fragment-hint"),
  fragmentHintText: byId("fragment-hint-text"),
  bandNames: byId<HTMLUListElement>("band-names"),
  answerForm: byId<HTMLFormElement>("answer-form"),
  answerInput: byId<HTMLInputElement>("answer-input"),
  suggestions: byId<HTMLUListElement>("suggestions"),
  strengthLabel: byId("strength-label"),
  strengthMeter: byId<HTMLMeterElement>("strength-meter"),
  strengthValue: byId<HTMLOutputElement>("strength-value"),
  areaButton: byId<HTMLButtonElement>("area-button"),
  fragmentButton: byId<HTMLButtonElement>("fragment-button"),
  skipButton: byId<HTMLButtonElement>("skip-button"),
  attemptNote: byId("attempt-note"),
  solvedKicker: byId("solved-kicker"),
  solvedName: byId("solved-name"),
  solvedCategory: byId("solved-category"),
  solvedArea: byId("solved-area"),
  solvedDistance: byId("solved-distance"),
  solvedConfidence: byId("solved-confidence"),
  solvedDescription: byId("solved-description"),
  sourceList: byId("source-list"),
  atlasRecordLink: byId<HTMLAnchorElement>("atlas-record-link"),
  nextButton: byId<HTMLButtonElement>("next-button"),
  completeRank: byId("complete-rank"),
  finalScore: byId("final-score"),
  shareGrid: byId("share-grid"),
  completeCopy: byId("complete-copy"),
  shareButton: byId<HTMLButtonElement>("share-button"),
  runStatus: byId("run-status"),
  elapsed: byId("elapsed"),
  soundButton: byId<HTMLButtonElement>("sound-button"),
  soundLabel: byId("sound-label"),
  aboutDialog: byId<HTMLDialogElement>("about-dialog"),
  seedDialog: byId<HTMLDialogElement>("seed-dialog"),
  creditsDialog: byId<HTMLDialogElement>("credits-dialog"),
  seedInput: byId<HTMLInputElement>("seed-input"),
  seedForm: byId<HTMLFormElement>("seed-form"),
  creditsList: byId("credits-list"),
  toast: byId("toast")
} as const

export type ReceiverState = "loading" | "play" | "solved" | "complete" | "error"

export const showReceiverState = (state: ReceiverState): void => {
  ui.loadingState.hidden = state !== "loading"
  ui.playState.hidden = state !== "play"
  ui.solvedState.hidden = state !== "solved"
  ui.completeState.hidden = state !== "complete"
  ui.errorState.hidden = state !== "error"
}

export const safeExternalHref = (value: string): string => {
  try {
    const url = new URL(value)
    return url.protocol === "https:" || url.protocol === "http:" ? url.href : "#"
  } catch {
    return "#"
  }
}

const textElement = <T extends HTMLElement>(tag: T, text: string): T => {
  tag.textContent = text
  return tag
}

export const renderRouteStrip = (expedition: Expedition, run: StoredRun, current: number): void => {
  const items = expedition.route.map((place, index) => {
    const record = run.records[index]
    const item = document.createElement("li")
    item.className = record ? `revealed ${record.status}` : index === current ? "current" : "pending"
    const container = record ? document.createElement("a") : document.createElement("div")
    if (container instanceof HTMLAnchorElement) {
      container.href = safeExternalHref(expedition.details[index]!.hit.url)
      container.target = "_blank"
      container.rel = "noopener"
      container.title = `Open ${place.name} in Atlas`
    }
    if (index === current && !record) item.setAttribute("aria-current", "step")
    container.appendChild(textElement(document.createElement("span"), String(index + 1).padStart(2, "0")))
    const status = record ? place.name : index === current ? "RECEIVING" : "ENCRYPTED"
    container.appendChild(textElement(document.createElement("small"), status))
    item.appendChild(container)
    return item
  })
  ui.routeStrip.replaceChildren(...items)
}

export const renderHints = (detail: PlaceDetail, fragment: string, hints: number): boolean => {
  const hasArea = detail.hit.place.area.length > 0
  const scan = hints >= (hasArea ? 2 : 1)
  ui.hintBox.hidden = hints === 0
  ui.areaHint.hidden = !hasArea || hints === 0
  ui.fragmentHint.hidden = !scan
  ui.areaHintText.textContent = detail.hit.place.area.join(" / ")
  ui.fragmentHintText.textContent = fragment
  ui.areaButton.disabled = !hasArea || hints >= 1
  ui.areaButton.title = hasArea ? "" : "This record has no area in Atlas"
  ui.fragmentButton.disabled = scan || (hasArea && hints === 0)
  return scan
}

export const renderSolved = (expedition: Expedition, run: StoredRun, index: number): void => {
  const detail = expedition.details[index]!
  const place = detail.hit.place
  const record = run.records[index]!
  ui.solvedKicker.textContent = record.status === "solved" ? "SIGNAL ACQUIRED" : "SIGNAL ABANDONED / PLACE REVEALED"
  ui.solvedName.textContent = place.name
  ui.solvedCategory.textContent = `${detail.hit.categoryName} · +${scoreRecord(record)} POINTS`
  ui.solvedArea.textContent = place.area.join(" / ") || "Unknown in Atlas"
  const previous = expedition.route[index - 1]
  ui.solvedDistance.textContent = previous ? `${formatDistance(distance(previous, expedition.route[index]!))} / STRAIGHT LINE` : "ORIGIN SIGNAL"
  ui.solvedConfidence.textContent = place.confidence.replaceAll("-", " ").toUpperCase()
  ui.solvedDescription.textContent = place.description ?? "No description is known in Atlas."
  ui.solvedDescription.hidden = place.description === undefined
  ui.atlasRecordLink.href = safeExternalHref(detail.hit.url)
  const sources = detail.sources.map((source) => {
    const link = document.createElement("a")
    link.href = safeExternalHref(source.url)
    link.target = "_blank"
    link.rel = "noopener"
    link.textContent = `SOURCE: ${source.name} · ${source.license} ↗`
    return link
  })
  ui.sourceList.replaceChildren(...sources)
  ui.nextButton.textContent = index === expedition.route.length - 1 ? "RECONSTRUCT TRANSMISSION →" : "INTERCEPT NEXT SIGNAL →"
}

export const renderComplete = (run: StoredRun): void => {
  const score = totalScore(run.records)
  const clean = run.records.filter((record) => record?.status === "solved" && record.attempts === 0 && record.hints === 0).length
  const skipped = run.records.filter((record) => record?.status === "skipped").length
  ui.completeRank.textContent = scoreRank(score)
  ui.finalScore.textContent = String(score).padStart(4, "0")
  ui.shareGrid.textContent = run.records.map(shareGlyph).join("")
  ui.shareGrid.setAttribute("aria-label", `${clean} clean locks, ${5 - clean - skipped} assisted locks, ${skipped} abandoned`)
  ui.completeCopy.textContent = `${clean}/5 clean locks. ${formatDuration((run.completedAt ?? Date.now()) - run.startedAt)} elapsed. Five real places; one route belonging to this frequency.`
}

export const renderCredits = (expedition: Expedition): void => {
  const sources = new Map<string, PlaceDetail["sources"][number]>()
  for (const detail of expedition.details) for (const source of detail.sources) sources.set(source.id, source)
  const paragraphs = [...sources.values()].map((source) => {
    const paragraph = document.createElement("p")
    const link = document.createElement("a")
    link.href = safeExternalHref(source.url)
    link.target = "_blank"
    link.rel = "noopener"
    link.textContent = `${source.name} ↗`
    paragraph.appendChild(link)
    paragraph.appendChild(document.createTextNode(` · ${source.license} · ${source.attribution}`))
    return paragraph
  })
  ui.creditsList.replaceChildren(...paragraphs)
}

export const downloadFieldCard = async (run: StoredRun): Promise<void> => {
  const canvas = createFieldCard(run)
  const blob = await new Promise<Blob>((resolve, reject) => canvas.toBlob((value) => value ? resolve(value) : reject(new Error("Field card encoding failed")), "image/png"))
  const url = URL.createObjectURL(blob)
  const link = document.createElement("a")
  link.href = url
  link.download = `drift-${run.seed}.png`
  link.click()
  setTimeout(() => URL.revokeObjectURL(url), 1_000)
}
