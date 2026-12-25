/**
 * Tells the harness that this browser is there: one voice for all its
 * windows. It says so when something about it changes, and every half minute
 * while it is in use.
 */

import { isFunctionNotFound } from '@/lib/errors'
import type { BrowserWindows, WindowMessage } from './browser-windows'
import {
  HarnessStarting,
  type Notice,
  type NoticesHarness,
  type Presence,
  type Shows,
} from './harness'

/** Without a key, a click or a touch for so long nobody is there. */
export const IN_USE_MS = 60_000
export const BEAT_MS = 30_000
/** The speaker missed its beat: the others look whether it is there. */
export const SPARE_BEAT_MS = 45_000
/** From one window to the next the focus is nowhere for a moment. */
const SETTLE_MS = 200
const RETRY_MS = 2_000
const USED_KEY = 'iii-notices-used-at'
/** How exactly the windows of a browser share when it was used. */
const USED_STEP_MS = 2_000
const INPUTS = ['pointerdown', 'keydown', 'touchstart'] as const

export interface PresenceEnv {
  window: Window
  windows: BrowserWindows
  harness: NoticesHarness
  deviceId: string
  shows: () => Shows
  /** Where in the order of events a question to the harness is. */
  mark: () => number
  /** `first`: since it started, or since the harness was out of reach. */
  answered: (open: Notice[], mark: number, first: boolean) => void
}

export class PresenceBeat {
  private usedAt = 0
  private said = ''
  private first = true
  private lost = false
  private over = true
  private beat: number | undefined
  private settle: number | undefined
  private idle: number | undefined
  private retry: number | undefined

  constructor(private readonly env: PresenceEnv) {}

  start(): () => void {
    const { window, harness } = this.env
    this.over = false
    this.first = true
    this.usedAt = this.stored()
    const onInput = () => this.used()
    const options = { capture: true, passive: true }
    for (const type of INPUTS) window.addEventListener(type, onInput, options)
    const offConnection = harness.onConnection((state) => {
      if (state !== 'connected') {
        this.lost = !this.first
        return
      }
      if (!this.lost) return
      this.lost = false
      this.again()
    })
    const offReady = harness.onReady(() => this.again())
    this.waitForBeat()
    // The other windows answer first, so that it speaks for all of them.
    this.settle = window.setTimeout(() => this.send(), SETTLE_MS)
    return () => {
      this.over = true
      for (const type of INPUTS)
        window.removeEventListener(type, onInput, options)
      offConnection()
      offReady()
      for (const timer of [this.beat, this.settle, this.idle, this.retry])
        window.clearTimeout(timer)
    }
  }

  inUse(): boolean {
    return this.env.windows.front() !== null && this.unusedFor() < IN_USE_MS
  }

  /** Something about this browser may be different now. */
  changed(): void {
    const { window, windows } = this.env
    if (this.over) return
    window.clearTimeout(this.settle)
    this.settle = window.setTimeout(() => {
      // Every window asks once, for itself; after that one asks for all.
      if (this.first || (windows.speaks && this.now() !== this.said))
        this.send()
      this.watchForIdle()
    }, SETTLE_MS)
  }

  /** The person did something about a notice: the harness is not to wait. */
  touched(): void {
    const { window } = this.env
    if (this.over || !this.inUse()) return
    window.clearTimeout(this.settle)
    this.settle = window.setTimeout(() => this.send(), SETTLE_MS)
  }

  heard(message: WindowMessage): void {
    if (message.type !== 'beat') return
    this.said = message.said
    this.waitForBeat()
  }

  /** The last window of this browser goes. */
  leave(): void {
    if (!this.env.windows.alone) return
    void this.env.harness
      .present({ ...this.presence(), chats: [], gone: true })
      .catch(() => {})
  }

  /** The harness may know nothing of this browser, and this one missed some. */
  private again(): void {
    this.first = true
    this.changed()
  }

  /** A key, a click or a touch, or a click on a system notice. */
  used(): void {
    const now = Date.now()
    const { window } = this.env
    const wasInUse = this.inUse()
    const step = now - this.stored() >= USED_STEP_MS
    this.usedAt = now
    if (step)
      try {
        window.localStorage.setItem(USED_KEY, String(now))
      } catch {
        // Storage blocked: each window knows of itself.
      }
    if (!wasInUse) this.changed()
  }

  private stored(): number {
    try {
      return Number(this.env.window.localStorage.getItem(USED_KEY)) || 0
    } catch {
      return 0
    }
  }

  private unusedFor(): number {
    const at = Math.max(this.usedAt, this.stored())
    return at === 0 ? Number.POSITIVE_INFINITY : Math.max(0, Date.now() - at)
  }

  private presence(): Presence {
    const { deviceId, windows, shows } = this.env
    const ago = this.unusedFor()
    return {
      device_id: deviceId,
      ...(Number.isFinite(ago) ? { used_at_ms_ago: ago } : {}),
      chats: windows.chatsInFront(),
      shows: shows(),
    }
  }

  /** All that is worth telling at once when it changes. */
  private now(): string {
    const { chats, shows } = this.presence()
    return JSON.stringify([this.inUse(), chats, shows])
  }

  private send(): void {
    if (this.over) return
    const { window, windows, harness, mark, answered } = this.env
    const asked = mark()
    this.said = this.now()
    windows.say({ type: 'beat', said: this.said })
    this.waitForBeat()
    this.watchForIdle()
    window.clearTimeout(this.retry)
    harness.present(this.presence()).then(
      (open) => {
        if (this.over) return
        const { first } = this
        this.first = false
        answered(open, asked, first)
      },
      (error: unknown) => {
        if (this.over || isFunctionNotFound(error)) return
        // Later it only misses one beat.
        if (!this.first && !(error instanceof HarnessStarting)) return
        this.retry = window.setTimeout(() => this.send(), RETRY_MS)
      },
    )
  }

  private waitForBeat(): void {
    const { window, windows } = this.env
    window.clearTimeout(this.beat)
    this.beat = window.setTimeout(
      () => void this.onBeat(),
      windows.speaks ? BEAT_MS : SPARE_BEAT_MS,
    )
  }

  private async onBeat(): Promise<void> {
    const { windows } = this.env
    if (this.over || !this.inUse()) return
    if (windows.speaks) this.send()
    // Without it another window speaks, and has something new to say.
    else if (await windows.isAlive(windows.speaker())) this.waitForBeat()
  }

  /** "In use" ends by itself; the harness hears of it when it does. */
  private watchForIdle(): void {
    const { window } = this.env
    window.clearTimeout(this.idle)
    if (!this.inUse()) return
    this.idle = window.setTimeout(
      () => (this.inUse() ? this.watchForIdle() : this.changed()),
      IN_USE_MS - this.unusedFor(),
    )
  }
}
