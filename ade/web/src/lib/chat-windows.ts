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

import type {
  DraftHandover,
  PassedOn,
  UnsavedDraft,
} from '@/hooks/lib/draft-handover'
import { hashForChatWindow } from '@/hooks/use-hash-route'
import { MainWindows, newWindowId } from '@/lib/chat-main-windows'
import { ChatPlaces, type Held } from '@/lib/chat-places'
import {
  chatWindowAddress,
  openNamedWindow,
  showsChat,
} from '@/lib/chat-window-browser'
import { hintChatWindow, hintedChatWindows } from '@/lib/chat-window-hint'
import { chatWindowName } from '@/lib/chat-window-identity'
import type { ChatWindowMessage } from '@/lib/chat-window-messages'
import { type ChatWindowTarget, parseTarget } from '@/lib/chat-window-target'
import { errText } from '@/lib/errors'

export const CHAT_WINDOW_BLOCKED =
  'Your browser blocked the window. Allow pop-ups for this page and try again.'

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
/** One that answered may still send a message and save its draft. */
const GIVING_BACK_MS = 60_000
/** A window hinted at that says nothing for so long is not there. */
const HINT_MS = 1_000
/** A window that has not shown its chat by then is given up. */
const OPENING_MS = 30_000
const OPENING_CHECK_MS = 500

export class ChatWindows extends ChatPlaces {
  readonly own: string | null
  private readonly id = newWindowId()
  private readonly env: ChatWindowsEnv
  private readonly mains: MainWindows
  private channel: BroadcastChannel | null = null
  private host: ChatWindowsHost | null = null
  private hasLeft = false
  private leaving = false
  /** Another window stopped waiting for this one and shows the chat. */
  private taken = false

  constructor(env: ChatWindowsEnv) {
    super(env.window)
    this.env = env
    this.own = env.own
    this.mains = new MainWindows(this.id, env.window, (m) => this.send(m))
    // Before the first drawing: no composer for a chat that is elsewhere.
    for (const id of hintedChatWindows(env.window))
      if (id !== env.own) this.held.set(id, { place: 'moving' })
  }

  // ── What the page reads ──

  /** This chat's window has let its chat go and only waits to be closed. */
  get left(): boolean {
    return this.hasLeft
  }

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
    const stopMains = this.mains.start()
    const onHide = () => this.sayGone()
    // Back from the browser's page cache: what it holds may be out of date.
    const onShow = (event: PageTransitionEvent) => {
      if (event.persisted) window.location.reload()
    }
    if (this.own !== null) {
      window.addEventListener('pagehide', onHide)
      window.addEventListener('pageshow', onShow)
      this.sayStart(this.own)
    }
    for (const [id, { place, holder }] of this.held) {
      if (place !== 'moving' || holder) continue
      this.startTimer(id, channel ? HINT_MS : 0, () => {
        hintChatWindow(window, id, false)
        this.release(id)
      })
    }
    this.send({ type: 'who' })
    return () => {
      stopMains()
      window.removeEventListener('pagehide', onHide)
      window.removeEventListener('pageshow', onShow)
      this.stopTimers()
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
    this.send({ type: 'give-back', id, at: Date.now() })
    this.startTimer(id, ANSWER_MS, () => this.takeWithoutAnswer(id))
  }

  /** In a chat's window: back to the main window, with this chat in front. */
  async returnToMain(): Promise<void> {
    const { own } = this
    if (own === null) return
    const target: ChatWindowTarget = { kind: 'chat', id: own }
    const main = await this.mains.find()
    const passed = await this.letGo()
    if (!passed) return
    if (main === null) this.env.become('#/', target)
    else this.leave(passed, () => this.mains.show(main, target))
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
    const main = await this.mains.find()
    if (main !== null) {
      this.mains.show(main, target)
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
        if (own !== null && !this.hasLeft) {
          hintChatWindow(this.env.window, own, true)
          this.send({ type: 'here', id: own, from: this.id })
        }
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
        else if (message.type === 'start') void this.giveWay()
        return
      case 'gone':
        // The other one of two, and this one stays.
        if (message.id === own) {
          if (!this.hasLeft) hintChatWindow(this.env.window, own, true)
        } else if (this.held.get(message.id)?.holder === message.from)
          this.takeBack(message.id, message.unsaved)
        return
      case 'handed-over':
        if (message.id !== own) return
        // On its way out it can only save them for whoever is next.
        if (this.hasLeft || this.leaving)
          void this.host?.takeBackDraft(own, message.unsaved).catch(() => {})
        else this.takeBack(own, message.unsaved)
        return
      case 'give-back':
        if (message.id === own && !this.hasLeft) void this.giveBack(message.at)
        return
      case 'giving-back':
        if (this.place(message.id) === 'asked')
          this.startTimer(message.id, GIVING_BACK_MS, () =>
            this.takeWithoutAnswer(message.id),
          )
        return
      case 'taken':
        if (message.id !== own) {
          if (this.held.has(message.id)) this.takeBack(message.id)
        } else if (!this.hasLeft) {
          this.taken = true
          void this.giveBack(0)
        }
        return
      case 'late':
        if (message.to !== this.id) return
        // Somebody may have opened it again since: then they are theirs.
        if (this.held.get(message.id)?.holder)
          this.send({ ...message, type: 'handed-over' })
        else this.takeBack(message.id, message.unsaved)
        return
      case 'kept':
        if (message.id === own) void this.yieldTo(message.reason)
        else {
          if (this.place(message.id) === 'asked')
            this.say(`The chat stays in its window: ${message.reason}`)
          this.sawWindow(message.id, message.from)
        }
        return
      case 'who-is-main':
        if (own === null) this.mains.answer(message.from)
        return
      case 'main':
        if (message.to === this.id) this.mains.heard(message)
        return
      case 'show': {
        const target = message.to === this.id && parseTarget(message.target)
        if (!target) return
        this.host?.show(target)
        this.env.window.focus()
      }
    }
  }

  /** `id` is in the window `holder`: what is unsent here goes there, unsaved. */
  private sawWindow(id: string, holder: string): void {
    this.stopTimer(id)
    this.hold(id, { place: 'away', holder })
    this.passOn(id, holder)
  }

  private passOn(id: string, holder: string): void {
    const stillThere = () => this.held.get(id)?.holder === holder
    void this.host
      ?.passOnDraft(id)
      .then(({ changed, unsaved }) => {
        if (stillThere()) {
          if (changed) this.send({ type: 'handed-over', id, unsaved })
        } else if (unsaved) this.takeBack(id, unsaved)
      })
      // A message still hangs: if it fails after all, its words go there too.
      .catch(() => {
        if (stillThere()) this.passOn(id, holder)
      })
  }

  /** Give the chat to the main window that asked `at` that time. */
  private async giveBack(at: number): Promise<void> {
    const { own } = this
    if (own === null || this.leaving) return
    // One the browser had stopped: nobody waits for its answer any more.
    if (Date.now() - at >= ANSWER_MS) this.taken = true
    else this.send({ type: 'giving-back', id: own })
    const passed = await this.letGo(() => this.taken)
    if (!passed) return
    if (!passed.along) {
      this.leave(passed)
      return
    }
    // The main window has gone on without: it writes the draft now.
    const main = await this.mains.find()
    if (main === null) this.stay(null, passed)
    else
      this.leave(passed, () =>
        this.send({ type: 'late', to: main, id: own, unsaved: passed.unsaved }),
      )
  }

  /** Leave the chat to a newer window, with the words that are not saved. */
  private async giveWay(): Promise<void> {
    const { own } = this
    const passed = await this.letGo(() => true)
    if (own !== null && passed)
      this.leave(passed, () => {
        const { changed, unsaved } = passed
        if (changed) this.send({ type: 'handed-over', id: own, unsaved })
      })
  }

  /** The older window can't go, so this newer one does. */
  private async yieldTo(reason: string): Promise<void> {
    const { own, host } = this
    if (own === null || !host || this.leaving || this.hasLeft) return
    this.say(`The chat stays in its other window: ${reason}`)
    if (host.hasUnsavedWork()) return
    this.leaving = true
    this.hold(own, { place: 'moving' })
    try {
      const passed = await host.passOnDraft(own)
      this.leave(passed, () => {
        const { changed, unsaved } = passed
        if (changed) this.send({ type: 'handed-over', id: own, unsaved })
      })
    } catch {
      this.leaving = false
      this.release(own)
    }
  }

  /**
   * Let this window's own draft go: saved, or `along` for a window that has
   * the chat already. `null` (and why) if it can't.
   */
  private async letGo(
    along: () => boolean = () => false,
  ): Promise<(PassedOn & { along: boolean }) | null> {
    const { own, host } = this
    if (own === null || !host || this.leaving) return null
    this.leaving = true
    this.hold(own, { place: 'moving' })
    try {
      if (host.hasUnsavedWork()) throw new Error(UNSAVED_WORK)
      await host.settleDraft(own)
      if (along()) return { ...(await host.passOnDraft(own)), along: true }
      await host.handOverDraft(own)
      return { changed: true, along: false }
    } catch (error) {
      this.stay(errText(error))
      return null
    }
  }

  /** The last step, unless something beside the chat was changed meanwhile. */
  private leave(passed: PassedOn, tell?: () => void): void {
    if (this.host?.hasUnsavedWork()) {
      this.stay(UNSAVED_WORK, passed)
      return
    }
    tell?.()
    this.closeWindow()
  }

  /** Not leaving after all: `passed` has what was let go already. */
  private stay(reason: string | null, passed?: PassedOn): void {
    const { own } = this
    if (own === null) return
    this.leaving = false
    this.taken = false
    if (passed) this.takeBack(own, passed.unsaved)
    else this.release(own)
    if (reason === null) {
      this.sayStart(own)
      return
    }
    this.say(`The chat stays here: ${reason}`)
    this.send({ type: 'kept', id: own, from: this.id, reason })
  }

  private takeWithoutAnswer(id: string): void {
    this.send({ type: 'taken', id })
    this.takeBack(id)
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

  // ── Small things ──

  private send(message: ChatWindowMessage): void {
    this.channel?.postMessage(message)
  }

  private sayStart(own: string): void {
    hintChatWindow(this.env.window, own, true)
    this.send({ type: 'start', id: own, from: this.id })
  }

  /** Once: the window is going, and this is all it may not have saved. */
  private sayGone(): void {
    if (this.own === null || this.hasLeft) return
    const unsaved = this.host?.unsavedDraft(this.own)
    hintChatWindow(this.env.window, this.own, false)
    this.send({
      type: 'gone',
      id: this.own,
      from: this.id,
      ...(unsaved ? { unsaved } : {}),
    })
  }
}
