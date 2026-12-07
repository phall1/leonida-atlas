/**
 * Subtle haptics where the browser has them (`navigator.vibrate`: Android
 * Chrome; iOS Safari has none and this does nothing). Short pulses only, for
 * moments the hand should feel: a sheet settling, a long-press peek, a find.
 */
export const HAPTIC = {
  /** A sheet or card settling into place. */
  tick: 6,
  /** A long press recognised. */
  press: 12,
  /** Something done: marked found, a link shared. */
  success: [10, 40, 18]
} as const

export const buzz = (pattern: number | ReadonlyArray<number>) => {
  try {
    const nav = globalThis.navigator as Navigator | undefined
    if (typeof nav?.vibrate === "function" && nav.userActivation?.hasBeenActive !== false) nav.vibrate(pattern as number | Array<number>)
  } catch {
    // Blocked by the browser (no user gesture yet, or a frame policy): no haptic, nothing else changes.
  }
}
