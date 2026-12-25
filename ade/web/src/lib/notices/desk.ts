/**
 * One window's part in showing what the harness sends. Every window of the
 * browser hears every event and keeps the same list; one of them shows the
 * toasts (`BrowserWindows.speaker`), and a sound or a system notice is made by
 * whichever window gets to it first (`oncePerBrowser`).
 */

import type { CompletionBellKind } from '@/lib/completion-bell'
import type { BrowserWindows, WindowMessage } from './browser-windows'
import {
  DismissedNotices,
  keepHeld,
  type NoticeRef,
  noticeKey,
  noticeRef,
  SettledNotices,
  takeHeld,
} from './dismissed'
import type { Notice, NoticeEvent, NoticesHarness, Shows } from './harness'
import type { NoticePermission } from './permission'
import {
  hasDesktopNotifications,
  hasNotificationSound,
  type NoticeSettings,
} from './settings'
import { SystemNotices } from './system-notice'
import { noticeTitle } from './words'

/** How long the window in front has to say that it shows a notice. */
export const TOOK_MS = 1_000
/** A window that goes may only reload: then it is back in front by then. */
export const HEIR_MS = 2_000
/** The harness is starting, or away for a moment. */
const TELL_AGAIN_MS = 2_000
const TELL_AT_MOST = 5
/** Take-backs remembered at most, the oldest go first. */
const MAX_REMEMBERED = 500

/** What the page around it does. */
export interface DeskHost {
  name: (notice: Notice) => string | undefined
  /** Called from the click itself. */
  openChat: (notice: Notice) => void
}

export interface DeskEnv {
  window: Window
  windows: BrowserWindows
  harness: NoticesHarness
  deviceId: string
  host: DeskHost
  settings: () => NoticeSettings
  permission: () => NoticePermission
  inUse: () => boolean
  /** The person is here, though they clicked outside the page. */
  used: () => void
  /** The person did something about a notice. */
  touched: () => void
  once: (key: string, act: () => Promise<boolean>) => Promise<boolean>
  play: (kind: CompletionBellKind) => Promise<boolean>
}

interface Entry {
  notice: Notice
  /** When it came, in the order of events. */
  at: number
  /** Its toast is up; the person may still be somewhere else. */
  drawn?: boolean
  /** The harness knows that it was shown. */
  told?: boolean
}

const NONE: readonly Notice[] = []

export class NoticeDesk {
  private readonly entries = new Map<string, Entry>()
  private readonly takenBack = new SettledNotices(MAX_REMEMBERED)
  private readonly dismissed: DismissedNotices
  private readonly waiting = new Map<string, () => void>()
  private readonly system = new SystemNotices()
  private readonly listeners = new Set<() => void>()
  private events = 0
  private shown: readonly Notice[] = NONE

  constructor(private readonly env: DeskEnv) {
    this.dismissed = new DismissedNotices(env.window)
  }

  // ── What the page and the presence read ──

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  /** The toasts of this window: the same list until one comes or goes. */
  readonly toasts = (): readonly Notice[] => this.shown

  readonly shows = (): Shows => {
    const { mode, onlyNeedsYou } = this.env.settings()
    return {
      sound: hasNotificationSound(mode),
      system: this.canNotify(),
      only_needs_you: onlyNeedsYou,
    }
  }

  readonly mark = (): number => this.events

  // ── What the harness says ──

  receive({ op, notice, ring, show_on }: NoticeEvent): void {
    this.events += 1
    const { id, revision } = notice
    const had = this.entries.get(id)?.notice
    if (op === 'take-back') {
      this.takenBack.add(notice)
      if (had && had.revision <= revision) this.drop(id)
      return
    }
    if (this.isOver(notice) || (had && revision < had.revision)) return
    if (ring === undefined && show_on === undefined) {
      if (had && had.revision < revision) this.update(notice)
      return
    }
    const rings = ring === this.env.deviceId
    if ((!rings && show_on !== 'all') || !this.wants(notice)) {
      // A newer one, for another device: the older is no longer true here.
      if (had && had.revision < revision) this.drop(id)
      return
    }
    if (had?.revision !== revision) {
      this.system.close(id)
      this.entries.set(id, { notice, at: this.events })
      this.refresh()
    }
    void this.show(notice)
    if (rings) void this.ring(notice)
  }

  /**
   * What is open by the harness's word, asked at `mark`: what is not in it any
   * more goes. Only the `first` answer adds something, without a sound: what
   * waits on the person, and what this page had up before a reload. "Done" is
   * open for a day, seen or not; one nobody could be told of rings by itself.
   */
  readonly reconcile = (open: Notice[], mark: number, first: boolean): void => {
    const known = new Map(open.map((notice) => [notice.id, notice]))
    for (const [id, { notice, at }] of [...this.entries]) {
      if (at > mark) continue
      const now = known.get(id)
      if (!now) this.drop(id)
      else if (now.revision > notice.revision) this.update(now)
    }
    if (!first) return
    const { window, windows } = this.env
    const held = new Set(takeHeld(window).map(noticeKey))
    for (const notice of open) {
      if (this.isOver(notice) || !this.wants(notice)) continue
      const wasUp = held.has(noticeKey(notice))
      if (this.entries.has(notice.id) || (notice.kind === 'done' && !wasUp))
        continue
      this.entries.set(notice.id, { notice, at: this.events })
      if (wasUp) void this.notify(notice, windows.id)
    }
    this.refresh()
  }

  // ── What the person does ──

  /** Its toast is on screen in this window. */
  readonly drawn = (notice: Notice): void => {
    const entry = this.entry(notice)
    if (!entry) return
    entry.drawn = true
    this.tellDrawn()
  }

  readonly dismiss = (notice: Notice): void => {
    if (!this.entry(notice)) return
    this.dismissed.add(notice)
    this.env.windows.say({ type: 'dismissed', ...noticeRef(notice) })
    this.drop(notice.id)
    this.env.touched()
  }

  readonly open = (notice: Notice): void => {
    this.env.used()
    this.dismiss(notice)
    this.env.host.openChat(notice)
  }

  // ── What the windows do ──

  heard(message: WindowMessage): void {
    switch (message.type) {
      case 'took':
        this.waiting.get(noticeKey(message))?.()
        return
      case 'dismissed':
        this.dismissed.note(message)
        if (this.entry(message)) this.drop(message.id)
        return
      case 'gone':
        this.env.window.setTimeout(() => {
          for (const held of message.held) {
            const entry = this.entry(held)
            if (entry) void this.notify(entry.notice, message.from)
          }
        }, HEIR_MS)
    }
  }

  /** Another window is in front, or shows another chat, or a choice changed. */
  readonly refresh = (): void => {
    const { windows, inUse } = this.env
    const looking = windows.front() !== null
    // Back at the console: from here on the toasts have it.
    if (looking)
      for (const notice of this.system.closeAll())
        if (notice.kind === 'done') this.dismiss(notice)
    const watched = windows.chatsInFront()
    const seen = windows.front() === windows.id && inUse()
    for (const { notice } of [...this.entries.values()]) {
      if (!this.wants(notice)) this.drop(notice.id)
      else if (seen && isOnScreen(notice, watched)) {
        this.tell(notice)
        // What needs the person is back once they leave it unsettled.
        if (notice.kind !== 'needs-you') this.dismiss(notice)
      }
    }
    // Behind another app the system's notice speaks, not a second one here.
    const here = ({ notice, drawn }: Entry) =>
      !isOnScreen(notice, watched) && (looking || drawn || !this.canNotify())
    const toasts = windows.speaks
      ? [...this.entries.values()].filter(here).map(({ notice }) => notice)
      : NONE
    if (!sameList(toasts, this.shown)) {
      this.shown = toasts
      for (const listener of this.listeners) listener()
    }
    this.tellDrawn()
  }

  /** This window goes: what it has up is for the others, or the next page. */
  leave(): void {
    const { window, windows } = this.env
    const held = [...this.system.closeAll(), ...this.shown].map(noticeRef)
    if (windows.alone) keepHeld(window, held)
    windows.say({ type: 'gone', held })
    // A timer may still be running here.
    this.entries.clear()
    this.refresh()
  }

  // ── Showing ──

  /** It says something else now, where it is shown: no news, and no sound. */
  private update(notice: Notice): void {
    const { id } = notice
    const { drawn, told } = this.entries.get(id) ?? {}
    if (!this.wants(notice)) {
      this.drop(id)
      return
    }
    this.entries.set(id, { notice, at: this.events, drawn, told })
    if (this.system.isUp(id)) this.raise(notice)
    this.refresh()
  }

  private async show(notice: Notice): Promise<void> {
    const { windows } = this.env
    const front = windows.front()
    if (front === windows.id) return
    if (front !== null) {
      if (await this.isTaken(notice)) return
      // It may only be slow. One that has crashed doesn't answer at all.
      if (await windows.isAlive(front)) return
    }
    await this.notify(notice)
  }

  /** A system notice, by the first window that can, while none is in front. */
  private async notify(notice: Notice, after = ''): Promise<void> {
    const { windows, once } = this.env
    const wanted = () =>
      windows.front() === null &&
      this.canNotify() &&
      this.entry(notice) !== undefined
    if (!wanted()) return
    await once(
      `system:${noticeKey(notice)}:${after}`,
      async () => wanted() && this.raise(notice),
    )
  }

  private raise(notice: Notice): boolean {
    const { host, window } = this.env
    return this.system.show(notice, noticeTitle(notice), host.name(notice), {
      shown: () => this.tell(notice),
      click: () => {
        window.focus()
        this.open(notice)
      },
    })
  }

  private async ring(notice: Notice): Promise<void> {
    const { windows, once, play, inUse } = this.env
    const wanted = () =>
      this.shows().sound &&
      this.wants(notice) &&
      !this.isOver(notice) &&
      !(inUse() && isOnScreen(notice, windows.chatsInFront()))
    const bad = notice.kind === 'failed' || notice.kind === 'limit'
    const rang = await once(`sound:${noticeKey(notice)}`, async () =>
      wanted() ? play(bad ? 'failed' : 'completed') : false,
    )
    // The sound was all of it: no toast over the chat itself, and none seen
    // behind another app. Unsaid, the next device would ring as well.
    const onlySound =
      windows.front() === null
        ? !this.canNotify()
        : isOnScreen(notice, windows.chatsInFront())
    if (rang && onlySound) this.tell(notice)
  }

  /** Whether the window in front has it, or it is over by itself. */
  private isTaken(notice: Notice): Promise<boolean> {
    const { window } = this.env
    const name = noticeKey(notice)
    return new Promise((resolve) => {
      const done = (taken: boolean) => {
        window.clearTimeout(timer)
        this.waiting.delete(name)
        resolve(taken)
      }
      const timer = window.setTimeout(() => done(false), TOOK_MS)
      this.waiting.set(name, () => done(true))
    })
  }

  // ── Small things ──

  private wants({ kind }: Notice): boolean {
    const { mode, onlyNeedsYou } = this.env.settings()
    return mode !== 'off' && !(onlyNeedsYou && kind === 'done')
  }

  private canNotify(): boolean {
    return (
      hasDesktopNotifications(this.env.settings().mode) &&
      this.env.permission() === 'granted'
    )
  }

  private entry({ id, revision }: NoticeRef): Entry | undefined {
    const entry = this.entries.get(id)
    return entry?.notice.revision === revision ? entry : undefined
  }

  private isOver(notice: Notice): boolean {
    return this.takenBack.has(notice) || this.dismissed.has(notice)
  }

  private drop(id: string): void {
    const entry = this.entries.get(id)
    if (!entry) return
    this.entries.delete(id)
    this.system.close(id)
    this.waiting.get(noticeKey(entry.notice))?.()
    this.refresh()
  }

  private tellDrawn(): void {
    const { windows } = this.env
    if (windows.front() !== windows.id) return
    for (const { notice, drawn } of this.entries.values())
      if (drawn) this.tell(notice)
  }

  /** The harness waits ten seconds for this, then tries the next way. */
  private tell(notice: Notice): void {
    const entry = this.entry(notice)
    if (!entry || entry.told) return
    entry.told = true
    const { window, windows, harness, deviceId } = this.env
    if (windows.front() === windows.id)
      windows.say({ type: 'took', ...noticeRef(notice) })
    const say = (again: number): Promise<void> =>
      harness.shown(deviceId, notice).catch(() => {
        if (again > 0) window.setTimeout(() => say(again - 1), TELL_AGAIN_MS)
      })
    void say(TELL_AT_MOST - 1)
  }
}

function sameList(a: readonly Notice[], b: readonly Notice[]): boolean {
  return a.length === b.length && a.every((notice, i) => notice === b[i])
}

/** All of a bundle's chats, or it still has something to say. */
function isOnScreen(
  { session_id, chats }: Notice,
  watched: readonly string[],
): boolean {
  return (chats ?? [session_id]).every((id) => watched.includes(id))
}
