import "./style.css"
import { Effect } from "effect"
import { loadCoastline, loadExpedition, type Expedition } from "./api.ts"
import { DriftRadio } from "./audio.ts"
import { DriftChart, waveformPath } from "./chart.ts"
import {
  bandScan,
  cleanSeed,
  dailySeed,
  formatDuration,
  hashSeed,
  isCorrectAnswer,
  plaintextFragment,
  shareText,
  shiftLetters,
  signalStrength,
  suggestedNames,
  totalScore,
  type StopRecord,
  type StoredRun
} from "./model.ts"
import { readRun, writeRun } from "./storage.ts"
import {
  downloadFieldCard,
  renderComplete,
  renderCredits,
  renderHints,
  renderRouteStrip,
  renderSolved,
  showReceiverState,
  ui
} from "./view.ts"

const url = new URL(globalThis.location.href)
const requestedSeed = url.searchParams.get("seed")
const today = dailySeed(new Date())
const seed = cleanSeed(requestedSeed ?? "") ?? today
const daily = seed === today
if (requestedSeed !== null && requestedSeed !== seed) {
  url.searchParams.set("seed", seed)
  history.replaceState(null, "", url)
}

const chart = (() => {
  try {
    return new DriftChart(ui.chart)
  } catch {
    ui.chartLoading.textContent = "CHART UNAVAILABLE · RECORD LINKS BELOW"
    return null
  }
})()
const radio = new DriftRadio()
let expedition: Expedition | null = null
let run: StoredRun | null = null
let cursor = 0
let attempts = 0
let hints = 0
let stageStartedAt = Date.now()
let toastTimer: ReturnType<typeof setTimeout> | undefined
let skipTimer: ReturnType<typeof setTimeout> | undefined
let skipArmed = false

const storage = (() => {
  try {
    return globalThis.localStorage
  } catch {
    return undefined
  }
})()

const showToast = (message: string): void => {
  if (toastTimer) clearTimeout(toastTimer)
  ui.toast.textContent = message
  ui.toast.hidden = false
  toastTimer = setTimeout(() => {
    ui.toast.hidden = true
  }, 3_200)
}

const shareUrl = (): string => {
  const target = new URL("/lab/drift/", globalThis.location.origin)
  target.searchParams.set("seed", seed)
  return target.href
}

const resetSkip = (): void => {
  skipArmed = false
  if (skipTimer) clearTimeout(skipTimer)
  ui.skipButton.textContent = "ABANDON SIGNAL"
}

const updateElapsed = (): void => {
  if (!run) return
  const elapsed = Math.max(0, (run.completedAt ?? Date.now()) - run.startedAt)
  ui.elapsed.textContent = formatDuration(elapsed)
}

const updateAttemptNote = (): void => {
  ui.attemptNote.textContent = attempts === 0 ? "CLEAN LOCKS SCORE 1,000" : `${attempts} FAILED LOCK${attempts === 1 ? "" : "S"} · MINIMUM SOLVED SCORE: 100`
}

const tuneDial = (): void => {
  const cipher = expedition?.ciphers[cursor]
  if (!cipher?.tuning) return
  const offset = ui.tuneRange.valueAsNumber
  ui.cipherText.textContent = shiftLetters(cipher.text, -offset)
  ui.tuneValue.value = offset.toString().padStart(2, "0")
  ui.listenButton.hidden = offset === 0
  repaintCarrier(offset)
  radio.setDial(offset)
}

const repaintCarrier = (offset: number): void => {
  const carrier = `${seed}:${cursor}`
  const base = 88 + (hashSeed(`${carrier}:mhz`) % 2_000) / 100
  ui.wavePath.setAttribute("d", waveformPath(carrier, String(offset)))
  ui.waveHz.textContent = `${(base + offset * .03).toFixed(2)} MHz`
}

const saveReceiver = (): void => {
  if (!run) return
  run = { ...run, receiver: { attempts, hints } }
  writeRun(storage, run)
}

const renderPlay = (current: Expedition): void => {
  const place = current.route[cursor]!
  const detail = current.details[cursor]!
  const cipher = current.ciphers[cursor]!
  showReceiverState("play")
  ui.signalNumber.textContent = `SIGNAL ${String(cursor + 1).padStart(2, "0")} / 05`
  ui.signalCategory.textContent = detail.hit.categoryName
  ui.cipherTitle.textContent = cipher.title
  ui.cipherText.textContent = cipher.text
  ui.cipherInstruction.textContent = cipher.instruction
  ui.tuner.hidden = !cipher.tuning
  ui.tuneRange.value = "0"
  ui.listenButton.hidden = true
  repaintCarrier(0)
  updateHints(current)
  updateAttemptNote()
  radio.setTarget(`${seed}:${cursor}`, place.name)
  updateStrength()
}

const render = (animateIndex: number | null = null): void => {
  if (!expedition || !run) return
  const complete = cursor >= expedition.route.length
  const record = run.records[cursor]
  const revealed = run.records.filter((item) => item !== null).length
  ui.seedValue.textContent = seed.toUpperCase()
  ui.frequencyNote.textContent = daily ? "DAILY UTC SIGNAL" : "CUSTOM SHARED SIGNAL"
  ui.liveScore.textContent = String(totalScore(run.records)).padStart(4, "0")
  ui.runStatus.textContent = `${revealed}/5 REVEALED`
  ui.chartReadout.textContent = `${expedition.signals.length.toLocaleString()} DISTINCT SIGNALS`
  ui.fitButton.hidden = !chart || revealed < 2
  renderRouteStrip(expedition, run, cursor)
  chart?.update(run.records, cursor, animateIndex)
  if (complete) {
    showReceiverState("complete")
    renderComplete(run)
  } else if (record) {
    showReceiverState("solved")
    renderSolved(expedition, run, cursor)
  } else {
    renderPlay(expedition)
  }
  updateElapsed()
}

const errorReason = (cause: unknown): string => {
  if (typeof cause === "object" && cause !== null && "reason" in cause) return String(cause.reason)
  return cause instanceof Error ? cause.message : String(cause)
}

const loadChart = async (current: DriftChart): Promise<void> => {
  try {
    current.setCoastline(await Effect.runPromise(loadCoastline))
    ui.chartLoading.hidden = true
  } catch {
    ui.chartLoading.hidden = true
    ui.chartReadout.textContent = "COASTLINE UNAVAILABLE · SIGNALS ONLY"
  }
}

const boot = async (): Promise<void> => {
  showReceiverState("loading")
  ui.receiver.setAttribute("aria-busy", "true")
  ui.seedValue.textContent = seed.toUpperCase()
  ui.frequencyNote.textContent = daily ? "DAILY UTC SIGNAL" : "CUSTOM SHARED SIGNAL"
  document.title = `DRIFT° / ${seed}`
  try {
    expedition = await Effect.runPromise(loadExpedition(seed))
    chart?.setExpedition(expedition)
    run = readRun(storage, seed, expedition.route.map((place) => place.id), Date.now())
    const firstPending = run.records.findIndex((record) => record === null)
    cursor = firstPending === -1 ? expedition.route.length : firstPending
    attempts = run.receiver?.attempts ?? 0
    hints = run.receiver?.hints ?? 0
    stageStartedAt = Date.now()
    renderCredits(expedition)
    render()
    if (chart) void loadChart(chart)
  } catch (cause) {
    ui.chartLoading.hidden = true
    ui.errorMessage.textContent = `${errorReason(cause).slice(0, 240)}. Check your connection, then retry.`
    showReceiverState("error")
  } finally {
    ui.receiver.setAttribute("aria-busy", "false")
  }
}

const renderNames = (list: HTMLUListElement, names: ReadonlyArray<string>): void => {
  list.replaceChildren(...names.map((name) => {
    const item = document.createElement("li")
    const button = document.createElement("button")
    button.type = "button"
    button.textContent = name
    button.addEventListener("click", () => setGuess(name))
    item.appendChild(button)
    return item
  }))
}

const updateHints = (current: Expedition): void => {
  const target = current.route[cursor]!
  const scan = renderHints(current.details[cursor]!, plaintextFragment(target.name, `${seed}:${cursor}`), hints)
  renderNames(ui.bandNames, scan ? bandScan(current.signals, target, seed) : [])
}

const setGuess = (guess: string): void => {
  ui.answerInput.value = guess
  updateStrength()
  ui.answerForm.querySelector("button")?.focus()
}

const updateStrength = (): void => {
  if (!expedition || !run || ui.playState.hidden) return
  const value = ui.answerInput.value
  const target = expedition.route[cursor]!
  const strength = signalStrength(value, target.name)
  ui.strengthMeter.value = strength
  ui.strengthValue.value = `${String(strength).padStart(2, "0")}%`
  ui.strengthLabel.textContent = strength === 100 ? "LOCK READY" : strength >= 75 ? "NEAR LOCK" : strength >= 45 ? "RESONATING" : strength >= 20 ? "STATIC" : "NO CARRIER"
  ui.answerInput.classList.remove("wrong")
  radio.setStrength(strength)
  renderNames(ui.suggestions, suggestedNames(expedition.signals, target.category, value))
}

const resolveCurrent = (status: StopRecord["status"]): void => {
  if (!expedition || !run || ui.playState.hidden) return
  const record: StopRecord = { status, attempts, hints, milliseconds: Math.max(0, Math.min(Date.now() - stageStartedAt, 31_536_000_000)) }
  const records = run.records.map((existing, index) => index === cursor ? record : existing)
  const completedAt = records.every((existing) => existing !== null) ? Date.now() : null
  run = { ...run, records, completedAt, receiver: { attempts: 0, hints: 0 } }
  writeRun(storage, run)
  const solvedIndex = cursor
  ui.answerInput.value = ""
  ui.suggestions.replaceChildren()
  ui.strengthMeter.value = 0
  ui.strengthValue.value = "00%"
  resetSkip()
  attempts = 0
  hints = 0
  radio.setStrength(0)
  if (status === "solved") radio.solved(solvedIndex)
  render(solvedIndex)
  ui.solvedName.focus()
}

function attemptLock(): void {
  if (!expedition || !run || ui.playState.hidden) return
  const answer = ui.answerInput.value.trim()
  if (!answer) {
    showToast("TYPE A DECODED PLACE NAME FIRST")
    ui.answerInput.focus()
    return
  }
  if (isCorrectAnswer(answer, expedition.route[cursor]!.name)) {
    resolveCurrent("solved")
    return
  }
  attempts = Math.min(attempts + 1, 999)
  saveReceiver()
  updateAttemptNote()
  ui.answerInput.classList.remove("wrong")
  requestAnimationFrame(() => ui.answerInput.classList.add("wrong"))
  radio.wrong()
  showToast(`NO LOCK / ${signalStrength(answer, expedition.route[cursor]!.name)}% SIGNAL MATCH`)
}

const nextSignal = (): void => {
  if (!expedition || !run || ui.solvedState.hidden) return
  cursor++
  attempts = 0
  hints = 0
  stageStartedAt = Date.now()
  resetSkip()
  render()
  if (cursor < expedition.route.length) ui.receiver.focus()
  else ui.completeRank.focus()
}

const navigateSeed = (next: string | null): void => {
  const target = new URL(globalThis.location.href)
  if (next) target.searchParams.set("seed", next)
  else target.searchParams.delete("seed")
  globalThis.location.assign(target)
}

const randomSeed = (): string => {
  const values = crypto.getRandomValues(new Uint32Array(2))
  return `drift-${values[0]!.toString(16)}${values[1]!.toString(16)}`
}

const openSeedDialog = (): void => {
  ui.seedInput.value = daily ? "" : seed
  ui.seedInput.setCustomValidity("")
  ui.frequencyFeedback.textContent = ""
  ui.seedDialog.showModal()
}

const copyText = async (text: string): Promise<boolean> => {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    const textarea = document.createElement("textarea")
    textarea.value = text
    textarea.style.position = "fixed"
    textarea.style.opacity = "0"
    textarea.readOnly = true
    const focused = document.activeElement
    const host = document.querySelector("dialog[open]") ?? document.body
    host.appendChild(textarea)
    try {
      textarea.select()
      return document.execCommand("copy")
    } catch {
      return false
    } finally {
      textarea.remove()
      if (focused instanceof HTMLElement) focused.focus({ preventScroll: true })
    }
  }
}

const shareExpedition = async (): Promise<void> => {
  if (!run) return
  const text = shareText(seed, run.records, shareUrl())
  if (navigator.share) {
    try {
      await navigator.share({ title: "DRIFT / LEONIDA", text })
      return
    } catch (cause) {
      if (cause instanceof DOMException && cause.name === "AbortError") return
    }
  }
  showToast(await copyText(text) ? "SPOILER-FREE RESULT COPIED" : "COPY FAILED / USE THE FREQUENCY URL")
}

const listen = (id: string, handler: () => void): void => {
  document.getElementById(id)?.addEventListener("click", handler)
}

ui.answerInput.addEventListener("input", updateStrength)
ui.tuneRange.addEventListener("input", tuneDial)
listen("tune-down", () => {
  ui.tuneRange.stepDown()
  tuneDial()
})
listen("tune-up", () => {
  ui.tuneRange.stepUp()
  tuneDial()
})
ui.listenButton.addEventListener("click", () => setGuess(ui.cipherText.textContent))
ui.answerForm.addEventListener("submit", (event) => {
  event.preventDefault()
  attemptLock()
})
ui.nextButton.addEventListener("click", nextSignal)
ui.areaButton.addEventListener("click", () => {
  if (!expedition || ui.areaButton.disabled) return
  hints = 1
  saveReceiver()
  updateHints(expedition)
  showToast("AREA PING RECEIVED / −150 ON THIS SIGNAL")
})
ui.fragmentButton.addEventListener("click", () => {
  if (!expedition || ui.fragmentButton.disabled) return
  hints++
  saveReceiver()
  updateHints(expedition)
  showToast("BAND SCAN RECEIVED / −150 ON THIS SIGNAL")
})
ui.skipButton.addEventListener("click", () => {
  if (!skipArmed) {
    skipArmed = true
    ui.skipButton.textContent = "CONFIRM ABANDON / 0 POINTS"
    showToast("TAP AGAIN TO ABANDON THIS SIGNAL")
    skipTimer = setTimeout(resetSkip, 4_000)
    return
  }
  resolveCurrent("skipped")
})
ui.fitButton.addEventListener("click", () => {
  if (!chart) return
  ui.fitButton.textContent = `FOCUS: ${chart.toggleFocus().toUpperCase()}`
})
ui.soundButton.addEventListener("click", async () => {
  ui.soundButton.disabled = true
  try {
    const enabled = await radio.toggle()
    ui.soundButton.setAttribute("aria-pressed", String(enabled))
    ui.soundButton.setAttribute("aria-label", enabled ? "Turn radio sound off" : "Turn radio sound on")
    ui.soundLabel.textContent = enabled ? "SOUND ON" : "SOUND OFF"
    if (enabled && expedition && cursor < expedition.route.length) radio.setStrength(signalStrength(ui.answerInput.value, expedition.route[cursor]!.name))
  } catch {
    showToast("WEBAUDIO IS UNAVAILABLE IN THIS BROWSER")
  } finally {
    ui.soundButton.disabled = false
  }
})
ui.seedForm.addEventListener("submit", (event) => {
  event.preventDefault()
  const cleaned = cleanSeed(ui.seedInput.value)
  if (!cleaned) {
    ui.seedInput.setCustomValidity("Use at least one letter or number.")
    ui.seedInput.reportValidity()
    return
  }
  navigateSeed(cleaned)
})
ui.seedInput.addEventListener("input", () => ui.seedInput.setCustomValidity(""))
listen("seed-button", openSeedDialog)
listen("frequency-value", openSeedDialog)
listen("copy-frequency-button", () => {
  void copyText(shareUrl()).then((copied) => {
    ui.frequencyFeedback.textContent = copied ? "PINNED FREQUENCY LINK COPIED" : "LINK: " + shareUrl()
  })
})
listen("about-button", () => ui.aboutDialog.showModal())
listen("credits-button", () => ui.creditsDialog.showModal())
listen("today-button", () => navigateSeed(null))
listen("random-button", () => navigateSeed(randomSeed()))
listen("new-frequency-button", () => navigateSeed(randomSeed()))
listen("retry-button", () => globalThis.location.reload())
listen("share-button", () => void shareExpedition())
listen("card-button", () => {
  if (!run) return
  void downloadFieldCard(run).then(() => showToast("FIELD CARD SAVED / NO ANSWERS INCLUDED")).catch(() => showToast("FIELD CARD EXPORT FAILED"))
})

document.querySelectorAll<HTMLButtonElement>("[data-close]").forEach((button) => {
  button.addEventListener("click", () => button.closest("dialog")?.close())
})
document.querySelectorAll<HTMLDialogElement>("dialog").forEach((dialog) => {
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close()
  })
})
document.addEventListener("keydown", (event) => {
  const target = event.target
  const typing = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement
  if (event.key === "/" && !typing && !document.querySelector("dialog[open]") && !ui.playState.hidden) {
    event.preventDefault()
    ui.answerInput.focus()
  }
})

const clock = setInterval(updateElapsed, 1_000)
globalThis.addEventListener("pagehide", (event) => {
  if ((event as PageTransitionEvent).persisted) return
  clearInterval(clock)
  chart?.dispose()
  void radio.dispose()
})
void boot()
