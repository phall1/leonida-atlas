import { hashSeed, randomFor } from "./model.ts"

/** A tiny WebAudio receiver. No files, network requests or autoplay. */
export class DriftRadio {
  private context: AudioContext | null = null
  private master: GainNode | null = null
  private filter: BiquadFilterNode | null = null
  private oscillators: Array<OscillatorNode> = []
  private enabled = false
  private baseFrequency = 62
  private offset = 0

  async toggle(): Promise<boolean> {
    if (!this.context) this.createReceiver()
    if (!this.context || !this.master) return false
    if (!this.enabled) {
      await this.context.resume()
      this.enabled = true
      this.master.gain.setTargetAtTime(0.035, this.context.currentTime, 0.08)
      this.setDial(this.offset)
    } else {
      this.master.gain.setTargetAtTime(0, this.context.currentTime, 0.03)
      await this.context.suspend()
      this.enabled = false
    }
    return this.enabled
  }

  setTarget(seed: string, name: string): void {
    const hash = hashSeed(`${seed}:audio:${name}`)
    this.baseFrequency = 48 + (hash % 43)
    this.setDial(0)
  }

  setDial(offset: number): void {
    this.offset = offset
    if (this.enabled) this.lock(this.baseFrequency * Math.pow(2, offset / 48))
  }

  setStrength(strength: number): void {
    if (!this.context || !this.filter || !this.master || !this.enabled) return
    this.filter.frequency.setTargetAtTime(130 + strength * 13, this.context.currentTime, 0.04)
    this.master.gain.setTargetAtTime(0.018 + strength * 0.00022, this.context.currentTime, 0.05)
  }

  wrong(): void {
    if (!this.context || !this.enabled) return
    const length = Math.floor(this.context.sampleRate * 0.13)
    const buffer = this.context.createBuffer(1, length, this.context.sampleRate)
    const channel = buffer.getChannelData(0)
    const random = randomFor(`static:${this.baseFrequency}`)
    for (let index = 0; index < length; index++) channel[index] = (random() * 2 - 1) * (1 - index / length)
    const source = this.context.createBufferSource()
    const gain = this.context.createGain()
    const filter = this.context.createBiquadFilter()
    filter.type = "bandpass"
    filter.frequency.value = 1_100
    filter.Q.value = 0.6
    gain.gain.value = 0.12
    source.buffer = buffer
    source.connect(filter).connect(gain).connect(this.context.destination)
    source.start()
  }

  solved(index: number): void {
    if (!this.context || !this.enabled) return
    const now = this.context.currentTime
    const root = 164.81 * Math.pow(2, (index % 5) / 12)
    ;[0, 7, 12, 19].forEach((semitones, note) => {
      const oscillator = this.context!.createOscillator()
      const gain = this.context!.createGain()
      const start = now + note * 0.075
      oscillator.type = "sine"
      oscillator.frequency.value = root * Math.pow(2, semitones / 12)
      gain.gain.setValueAtTime(0, start)
      gain.gain.linearRampToValueAtTime(0.09, start + 0.015)
      gain.gain.exponentialRampToValueAtTime(0.0001, start + 0.65)
      oscillator.connect(gain).connect(this.context!.destination)
      oscillator.start(start)
      oscillator.stop(start + 0.7)
    })
  }

  private createReceiver(): void {
    this.context = new AudioContext()
    this.master = this.context.createGain()
    this.filter = this.context.createBiquadFilter()
    this.master.gain.value = 0
    this.filter.type = "lowpass"
    this.filter.frequency.value = 250
    this.filter.Q.value = 3
    this.filter.connect(this.master).connect(this.context.destination)
    const voices: Array<{ type: OscillatorType; ratio: number; gain: number }> = [
      { type: "sine", ratio: 1, gain: 0.55 },
      { type: "triangle", ratio: 2.01, gain: 0.11 },
      { type: "sine", ratio: 3.99, gain: 0.05 }
    ]
    for (const voice of voices) {
      const oscillator = this.context.createOscillator()
      const gain = this.context.createGain()
      oscillator.type = voice.type
      oscillator.frequency.value = this.baseFrequency * voice.ratio
      gain.gain.value = voice.gain
      oscillator.connect(gain).connect(this.filter)
      oscillator.start()
      this.oscillators.push(oscillator)
    }
  }

  private lock(base: number): void {
    if (!this.context) return
    const ratios = [1, 2.01, 3.99]
    this.oscillators.forEach((oscillator, index) => {
      oscillator.frequency.cancelScheduledValues(this.context!.currentTime)
      oscillator.frequency.setTargetAtTime(base * ratios[index]!, this.context!.currentTime, 0.12)
    })
  }

  async dispose(): Promise<void> {
    for (const oscillator of this.oscillators) oscillator.stop()
    this.oscillators = []
    if (this.context) await this.context.close()
    this.context = null
  }
}
