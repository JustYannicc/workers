/**
 * Chats in browser windows of their own. A window opened at
 * `#/chat/<session id>` is the whole app around that one chat; every other
 * window of this browser shows, where the chat would be, that it is there.
 *
 * The windows talk over a BroadcastChannel, one per engine, so this holds for
 * one browser and not across devices. A chat's window says `start` when it
 * boots, `here` when somebody asks, and `gone` when it goes. The draft has one
 * holder at a time and passes through the session on the way
 * (`hooks/lib/draft-handover.ts`).
 *
 * One instance per page, made by the app and handed down by
 * `ChatWindowsProvider`; the constructor takes what a test needs to fake.
 */

import type { DraftHandover, UnsavedDraft } from '@/hooks/lib/draft-handover'
import { chatWindowFromHash, hashForChatWindow } from '@/hooks/use-hash-route'
import {
  chatWindowAddress,
  openNamedWindow,
  showsChat,
} from '@/lib/chat-window-browser'
import { chatWindowName } from '@/lib/chat-window-identity'
import type { ChatWindowTarget } from '@/lib/chat-window-target'
import { errText } from '@/lib/errors'

export const CHAT_WINDOW_BLOCKED =
  'Your browser blocked the window. Allow pop-ups for this page and try again.'

/**
 * Where a chat is, seen from this window:
 * - `here`: nowhere else, so this window may show it
 * - `opening`: its window is on the way
 * - `away`: in its own window
 * - `asked`: in its own window, which was asked to give it back
 * - `moving`: its draft is on the way here
 */
export type ChatPlace = 'here' | 'opening' | 'away' | 'asked' | 'moving'

type ChatWindowMessage =
  | { type: 'who' }
  | { type: 'start' | 'here'; id: string; from: string }
  | { type: 'gone'; id: string; from: string; unsaved?: UnsavedDraft }
  | { type: 'handed-over'; id: string; from: string }
  | { type: 'give-back'; id: string }
  | { type: 'giving-back'; id: string }
  | { type: 'kept'; id: string; reason: string }
  | { type: 'who-is-main'; from: string }
  | { type: 'main'; to: string; from: string; focusedAt: number }
  | { type: 'show'; to: string; target: ChatWindowTarget }

/** What the page around it does for it, bound once the stores are up. */
export interface ChatWindowsHost extends DraftHandover {
  /** Show `target` in this window, which is a main one or has no main one. */
  show: (target: ChatWindowTarget) => void
  /** A page beside the chat holds work that closing would lose. */
  hasUnsavedWork: () => boolean
}

export interface ChatWindowsEnv {
  /** The chat this window is for; `null` in a main window. */
  own: string | null
  /** `null` where the browser has no BroadcastChannel. */
  openChannel: () => BroadcastChannel | null
  /** Turn this window into another one: `hash` is a chat's or a main window's. */
  become: (hash: string, next?: ChatWindowTarget) => void
  window: Window
}

const UNSAVED_WORK = 'Save or discard the changes beside it first.'

const ANSWER_MS = 2_000
/** How long the main windows have to say so, and the rest after the first. */
const MAIN_ANSWER_MS = 600
const MAIN_CHOICE_MS = 120
/** A window that has not shown its chat by then is given up. */
const OPENING_MS = 30_000
const OPENING_CHECK_MS = 500

interface Held {
  place: Exclude<ChatPlace, 'here'>
  /** The window that has it; none while it is only on the way. */
  holder?: string
}

function newWindowId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`
}

export class ChatWindows {
  readonly own: string | null
  private readonly id = newWindowId()
  private readonly env: ChatWindowsEnv
  private channel: BroadcastChannel | null = null
  private host: ChatWindowsHost | null = null
  private readonly held = new Map<string, Held>()
  private readonly listeners = new Set<() => void>()
  private readonly timers = new Map<string, number>()
  private mains: { from: string; focusedAt: number }[] = []
  private onMain: (() => void) | null = null
  private focusedAt = 0
  private noticeText: string | null = null
  private hasLeft = false
  private leaving = false

  constructor(env: ChatWindowsEnv) {
    this.env = env
    this.own = env.own
  }

  // ── What the page reads ──

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  place(id: string): ChatPlace {
    return this.held.get(id)?.place ?? 'here'
  }

  /** The last thing that went wrong, for the person. */
  get notice(): string | null {
    return this.noticeText
  }

  /** This chat's window has let its chat go and only waits to be closed. */
  get left(): boolean {
    return this.hasLeft
  }

  readonly clearNotice = (): void => this.say(null)

  // ── Coming and going ──

  /** Join the other windows; the returned function leaves without a word. */
  start(host: ChatWindowsHost): () => void {
    const { window } = this.env
    this.host = host
    const channel = this.env.openChannel()
    this.channel = channel
    if (channel)
      channel.onmessage = (event: MessageEvent<ChatWindowMessage>) =>
        this.receive(event.data)
    const onFocus = () => {
      this.focusedAt = Date.now()
    }
    const onHide = () => this.sayGone()
    // Back from the browser's page cache: what it holds may be out of date.
    const onShow = (event: PageTransitionEvent) => {
      if (event.persisted) window.location.reload()
    }
    window.addEventListener('focus', onFocus)
    if (window.document.hasFocus()) onFocus()
    if (this.own !== null) {
      window.addEventListener('pagehide', onHide)
      window.addEventListener('pageshow', onShow)
      this.send({ type: 'start', id: this.own, from: this.id })
    }
    this.send({ type: 'who' })
    return () => {
      window.removeEventListener('focus', onFocus)
      window.removeEventListener('pagehide', onHide)
      window.removeEventListener('pageshow', onShow)
      for (const id of [...this.timers.keys()]) this.stopTimer(id)
      channel?.close()
      this.channel = null
      this.host = null
    }
  }

  /**
   * Open `id` in its own window, or bring that window to the front. Called
   * from the click itself: later the browser would block the window.
   */
  open(id: string): void {
    const { window } = this.env
    if (this.place(id) === 'opening' || !this.host) return
    const popup = openNamedWindow(window, chatWindowName(id))
    if (!popup) {
      this.say(CHAT_WINDOW_BLOCKED)
      return
    }
    if (showsChat(popup, id)) {
      popup.focus()
      return
    }
    this.say(null)
    // From here on no composer of this window holds the draft.
    this.hold(id, { place: 'opening' })
    void this.host
      .handOverDraft(id)
      .then(() => {
        popup.location.replace(chatWindowAddress(window, id))
        this.awaitWindow(id, popup)
      })
      .catch((error: unknown) => {
        popup.close()
        this.release(id)
        this.say(`The chat stays here: ${errText(error)}`)
      })
  }

  /** Ask the chat's window to give it back; without an answer it is gone. */
  bringBack(id: string): void {
    const held = this.held.get(id)
    if (held?.place !== 'away') return
    this.hold(id, { ...held, place: 'asked' })
    this.send({ type: 'give-back', id })
    this.startTimer(id, ANSWER_MS, () => this.takeBack(id))
  }

  /** In a chat's window: back to the main window, with this chat in front. */
  async returnToMain(): Promise<void> {
    const { own } = this
    if (own === null) return
    const target: ChatWindowTarget = { kind: 'chat', id: own }
    const main = await this.findMain()
    if (!(await this.letGo())) return
    if (main === null) {
      this.env.become('#/', target)
      return
    }
    this.showIn(main, target)
    this.closeWindow()
  }

  /**
   * In a chat's window, what belongs in the main one: another chat, a new
   * one, a page. With no main window open it opens in this one.
   */
  async goTo(target: ChatWindowTarget): Promise<void> {
    if (target.kind === 'chat' && this.place(target.id) === 'away') {
      this.open(target.id)
      return
    }
    const main = await this.findMain()
    if (main !== null) {
      this.showIn(main, target)
      return
    }
    // A page fits beside the chat; a chat takes the whole window.
    if (target.kind === 'screen') {
      this.host?.show(target)
      return
    }
    if (!(await this.letGo())) return
    if (target.kind === 'chat') this.env.become(hashForChatWindow(target.id))
    else this.env.become('#/', target)
  }

  /** Close this window. One the browser won't close says that it is done. */
  readonly closeWindow = (): void => {
    if (this.host?.hasUnsavedWork()) {
      this.say(UNSAVED_WORK)
      return
    }
    this.sayGone()
    this.hasLeft = true
    // The chat is no longer this window's to write in.
    if (this.own !== null) this.hold(this.own, { place: 'moving' })
    // Nobody finds this window as the chat's any more.
    this.env.window.name = ''
    this.env.window.close()
  }

  // ── What the others say ──

  private receive(message: ChatWindowMessage): void {
    const { own } = this
    switch (message.type) {
      case 'who':
        if (own !== null && !this.hasLeft)
          this.send({ type: 'here', id: own, from: this.id })
        return
      case 'start':
      case 'here':
        // Only a window that starts takes a chat from another: an older one
        // may still say `here` on its way out.
        if (message.id !== own) {
          if (message.type === 'start' || !this.held.get(message.id)?.holder)
            this.sawWindow(message.id, message.from)
        }
        // The same chat in a newer window: that one keeps it.
        else if (message.type === 'start') void this.giveBack()
        return
      case 'gone':
        if (this.held.get(message.id)?.holder === message.from)
          this.takeBack(message.id, message.unsaved)
        return
      case 'handed-over':
        if (message.id === own && !this.hasLeft) this.takeBack(message.id)
        return
      case 'give-back':
        if (message.id === own && !this.hasLeft) {
          this.send({ type: 'giving-back', id: own })
          void this.giveBack()
        }
        return
      case 'giving-back':
        this.stopTimer(message.id)
        return
      case 'kept': {
        const held = this.held.get(message.id)
        if (held?.place !== 'asked') return
        this.stopTimer(message.id)
        this.hold(message.id, { ...held, place: 'away' })
        this.say(`The chat stays in its window: ${message.reason}`)
        return
      }
      case 'who-is-main':
        if (own === null)
          this.send({
            type: 'main',
            to: message.from,
            from: this.id,
            focusedAt: this.focusedAt,
          })
        return
      case 'main':
        if (message.to !== this.id) return
        this.mains.push(message)
        this.onMain?.()
        return
      case 'show':
        if (message.to !== this.id) return
        this.host?.show(message.target)
        this.env.window.focus()
    }
  }

  /** `id` is in the window `holder`: whatever is unsent here goes there. */
  private sawWindow(id: string, holder: string): void {
    this.stopTimer(id)
    this.hold(id, { place: 'away', holder })
    void this.host
      ?.handOverDraft(id)
      .then((had) => {
        if (had) this.send({ type: 'handed-over', id, from: this.id })
      })
      // Not saved: the copy stays here and shows again with the chat.
      .catch(() => {})
  }

  /** Let the draft go and close; the chat's next place is not this window. */
  private async giveBack(): Promise<void> {
    const { own } = this
    if (own === null || !(await this.letGo())) return
    this.send({ type: 'handed-over', id: own, from: this.id })
    this.closeWindow()
  }

  /** Save and forget this window's own draft; `false` (and why) if it can't. */
  private async letGo(): Promise<boolean> {
    const { own, host } = this
    if (own === null || !host || this.leaving) return false
    this.leaving = true
    this.hold(own, { place: 'moving' })
    try {
      if (host.hasUnsavedWork()) throw new Error(UNSAVED_WORK)
      await host.handOverDraft(own)
      return true
    } catch (error) {
      const reason = errText(error)
      this.leaving = false
      this.release(own)
      this.say(`The chat stays here: ${reason}`)
      this.send({ type: 'kept', id: own, reason })
      return false
    }
  }

  private takeBack(id: string, unsaved?: UnsavedDraft): void {
    this.stopTimer(id)
    const moving: Held = { place: 'moving' }
    this.hold(id, moving)
    void (this.host?.takeBackDraft(id, unsaved) ?? Promise.resolve())
      .catch(() =>
        this.say(
          'What you had not sent in that chat could not be read. Reload the page to see it.',
        ),
      )
      // Unless a window took it again meanwhile.
      .finally(() => {
        if (this.held.get(id) === moving) this.release(id)
      })
  }

  /** The window opened here: until it says so itself, watch for its end. */
  private awaitWindow(id: string, popup: Window): void {
    const until = Date.now() + OPENING_MS
    const check = () => {
      if (this.place(id) !== 'opening') return
      const late = Date.now() > until
      if (!popup.closed && !late) {
        this.startTimer(id, OPENING_CHECK_MS, check)
        return
      }
      if (late) {
        popup.close()
        this.say('The window did not open the chat, so it is back here.')
      }
      this.takeBack(id)
    }
    this.startTimer(id, OPENING_CHECK_MS, check)
  }

  // ── The main window ──

  /** The main window used last, or `null` when none answers. */
  private findMain(): Promise<string | null> {
    if (!this.channel) return Promise.resolve(null)
    this.mains = []
    return new Promise((resolve) => {
      const { window } = this.env
      const settle = () => {
        window.clearTimeout(timer)
        this.onMain = null
        const [last] = this.mains.sort((a, b) => b.focusedAt - a.focusedAt)
        resolve(last?.from ?? null)
      }
      let timer = window.setTimeout(settle, MAIN_ANSWER_MS)
      this.onMain = () => {
        if (this.mains.length > 1) return
        window.clearTimeout(timer)
        timer = window.setTimeout(settle, MAIN_CHOICE_MS)
      }
      this.send({ type: 'who-is-main', from: this.id })
    })
  }

  private showIn(main: string, target: ChatWindowTarget): void {
    this.send({ type: 'show', to: main, target })
    // A page may bring the window that opened it to the front; one that was
    // merely told to can only ask (`focus` above), and may be refused.
    try {
      const opener = this.env.window.opener as Window | null
      if (opener && chatWindowFromHash(opener.location.hash) === null)
        opener.focus()
    } catch {
      // Somewhere else by now.
    }
  }

  // ── Small things ──

  private send(message: ChatWindowMessage): void {
    this.channel?.postMessage(message)
  }

  /** Once: the window is going, and this is all it may not have saved. */
  private sayGone(): void {
    if (this.own === null || this.hasLeft) return
    const unsaved = this.host?.unsavedDraft(this.own)
    this.send({
      type: 'gone',
      id: this.own,
      from: this.id,
      ...(unsaved ? { unsaved } : {}),
    })
  }

  private say(text: string | null): void {
    if (this.noticeText === text) return
    this.noticeText = text
    this.emit()
  }

  private hold(id: string, held: Held): void {
    this.held.set(id, held)
    this.emit()
  }

  private release(id: string): void {
    this.stopTimer(id)
    this.held.delete(id)
    this.emit()
  }

  private startTimer(id: string, ms: number, run: () => void): void {
    this.stopTimer(id)
    this.timers.set(id, this.env.window.setTimeout(run, ms))
  }

  private stopTimer(id: string): void {
    const timer = this.timers.get(id)
    if (timer !== undefined) this.env.window.clearTimeout(timer)
    this.timers.delete(id)
  }

  private emit(): void {
    for (const listener of this.listeners) listener()
  }
}
