import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createDraftHandover } from '@/hooks/lib/draft-handover'
import {
  draftSaveIsRedundant,
  type SavedDraft,
} from '@/hooks/use-conversations'
import { createDraftAttachmentStore } from '@/lib/attachments/draft-attachments'
import type { Conversation } from '@/types/chat'
import { beginChatSend, chatSendsSettled } from './chat-sends'
import type { ChatWindowTarget } from './chat-window-target'
import { GIVING_BACK_MS, SEND_WAIT_MS } from './chat-window-times'
import { CHAT_WINDOW_BLOCKED, ChatWindows } from './chat-windows'

const ID = 'team/a::1'
const ADDRESS = 'http://ade.test/?x=1#/chat/team%2Fa%3A%3A1'

/** Every channel of the browser; a message reaches all but its sender. */
const channels = new Set<FakeChannel>()
class FakeChannel {
  onmessage: ((event: { data: unknown }) => void) | null = null
  constructor() {
    channels.add(this)
  }
  postMessage(data: unknown) {
    for (const other of channels)
      if (other !== this)
        queueMicrotask(() => other.onmessage?.({ data: structuredClone(data) }))
  }
  close() {
    channels.delete(this)
  }
}

/** The chat's session on the server: its draft, and whether it takes a save. */
let server = ''
let serverDown = false
/** Set: a save waits until the test lets it through. */
let heldSave: Promise<void> | null = null
vi.mock('@/lib/sessions/api', () => ({
  getSession: async () => ({ draft: server }),
  setSessionDraft: async (_id: string, text: string | null) => {
    await heldSave
    if (serverDown) throw new Error('disk full')
    server = text ?? ''
  },
}))

/** The browser's localStorage, shared by its windows. */
const storage = new Map<string, string>()
const localStorage = {
  getItem: (key: string) => storage.get(key) ?? null,
  setItem: (key: string, value: string) => storage.set(key, value),
  removeItem: (key: string) => storage.delete(key),
}

class FakeWindow extends EventTarget {
  closed = false
  closable = true
  opener: FakeWindow | null = null
  focus = vi.fn()
  reload = vi.fn()
  screen = { availWidth: 1440, availHeight: 900 }
  document = { hasFocus: () => false }
  setTimeout = (run: () => void, ms: number) => setTimeout(run, ms)
  clearTimeout = (timer: number) => clearTimeout(timer)
  localStorage = localStorage
  location: Record<string, unknown>
  constructor(
    public name = '',
    href = 'about:blank',
  ) {
    super()
    const parts = (url: string) => {
      const { origin, pathname, search, hash } = new URL(url)
      return { href: url, origin, pathname, search, hash }
    }
    this.location = {
      ...parts(href),
      reload: this.reload,
      replace: (url: string) => Object.assign(this.location, parts(url)),
    }
  }
  open = vi.fn((_url: string, _name: string, _features: string) => {
    return null as FakeWindow | null
  })
  close = vi.fn(() => {
    if (this.closable) {
      this.closed = true
      this.dispatchEvent(new Event('pagehide'))
    }
  })
}

const pages: (() => void)[] = []

/** A page of the app: its windows, and the draft of the one chat there is. */
function page(
  own: string | null,
  browserWindow = new FakeWindow('', 'http://ade.test/?x=1#/'),
  { channel = true } = {},
) {
  const shown: ChatWindowTarget[] = []
  const became: [string, ChatWindowTarget | undefined][] = []
  const beside = { unsaved: false }
  // Each window counts its own messages.
  const sends = `window ${pages.length}`
  let record = { id: ID, draftText: server } as Conversation
  const texts = new Map<string, string>()
  const lastSaved = new Map<string, SavedDraft>()
  const uploads = new Map<string, Promise<void>>()
  const saves = new Map<string, Promise<void>>()
  const drafts = createDraftHandover({
    shared: true,
    conversation: () => record,
    patch: (_id, patch) => {
      record = patch(record)
    },
    texts,
    attachments: createDraftAttachmentStore(),
    lastSaved,
    sent: new Map(),
    read: new Map(),
    sendsSettled: (_id, ms) => chatSendsSettled(sends, ms),
    uploads,
    saves,
    flush: () => {},
    cancel: () => {},
    isSaved: draftSaveIsRedundant,
  })
  const windows = new ChatWindows({
    own,
    window: browserWindow as unknown as Window,
    openChannel: () =>
      channel ? (new FakeChannel() as unknown as BroadcastChannel) : null,
    become: (hash, next) => became.push([hash, next]),
  })
  const stop = windows.start({
    ...drafts,
    show: (target) => shown.push(target),
    hasUnsavedWork: () => beside.unsaved,
  })
  pages.push(stop)
  return {
    windows,
    shown,
    became,
    beside,
    /** A message leaves the composer; the answer says that it arrived. */
    send: () => beginChatSend(sends),
    uploads,
    saves,
    stop,
    window: browserWindow,
    draft: {
      get text() {
        return texts.get(ID) ?? record.draftText ?? ''
      },
    },
    type: (text: string) => void texts.set(ID, text),
    /** The save half a second after the last key. */
    saved: () => {
      server = texts.get(ID) ?? server
      lastSaved.set(ID, { text: server })
    },
  }
}

/** The browser gives `main` a new window for the chat, which then boots. */
function openedFrom(main: ReturnType<typeof page>) {
  const popup = new FakeWindow(`iii-chat-${ID}`)
  popup.opener = main.window
  main.window.open.mockReturnValue(popup)
  main.windows.open(ID)
  return popup
}
const settle = (ms = 10) => vi.advanceTimersByTimeAsync(ms)

beforeEach(() => {
  vi.useFakeTimers()
  channels.clear()
  server = ''
  serverDown = false
  heldSave = null
  storage.clear()
  vi.stubGlobal('window', { localStorage })
})
afterEach(() => {
  for (const stop of pages.splice(0)) stop()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

/** A main window and the chat's own, opened from it with `text` unsent. */
async function pair(text = '') {
  const main = page(null)
  if (text) main.type(text)
  const popup = openedFrom(main)
  await settle()
  const own = page(ID, popup)
  await settle()
  return { main, own, popup }
}

describe('opening a chat in its own window', () => {
  it('opens inside the click, hands the draft over, then sets the address', async () => {
    const main = page(null)
    main.type('half a thought')
    const popup = openedFrom(main)
    // Before anything is awaited: later the browser blocks it.
    expect(main.window.open).toHaveBeenCalledWith(
      '',
      `iii-chat-${ID}`,
      'popup=yes,width=1080,height=800',
    )
    expect(popup.location.href).toBe('about:blank')
    expect(main.windows.place(ID)).toBe('opening')
    await settle()
    expect(server).toBe('half a thought')
    expect(main.draft.text).toBe('')
    expect(popup.location.href).toBe(ADDRESS)

    page(ID, popup)
    await settle()
    expect(main.windows.place(ID)).toBe('away')
    expect(main.windows.place('another')).toBe('here')
  })

  it('says so when the browser blocks it, and the chat stays', async () => {
    const main = page(null)
    main.type('keep me')
    main.window.open.mockReturnValue(null)
    main.windows.open(ID)
    await settle()
    expect(main.windows.notice).toBe(CHAT_WINDOW_BLOCKED)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('keep me')
  })

  it('closes the window and keeps the draft when it could not be saved', async () => {
    const main = page(null)
    main.type('keep me')
    serverDown = true
    const popup = openedFrom(main)
    await settle()
    expect(popup.closed).toBe(true)
    expect(popup.location.href).toBe('about:blank')
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('keep me')
    expect(main.windows.notice).toContain('disk full')
  })

  it('only brings the window to the front the second time', async () => {
    const { main, popup } = await pair()
    const { href } = popup.location
    main.windows.open(ID)
    await settle()
    expect(popup.focus).toHaveBeenCalledOnce()
    expect(popup.location.href).toBe(href)
    expect(main.windows.place(ID)).toBe('away')
  })

  it('takes the chat back when the window was closed before it loaded', async () => {
    const main = page(null)
    main.type('half a thought')
    const popup = openedFrom(main)
    await settle()
    popup.closed = true
    await settle(500)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('half a thought')
  })
})

describe('while a chat is in its own window', () => {
  it('is known to a main window that opens later', async () => {
    await pair()
    const late = page(null)
    await settle()
    expect(late.windows.place(ID)).toBe('away')
  })

  it('stays when the main window closes', async () => {
    const { main, own, popup } = await pair()
    main.stop()
    await settle(5_000)
    expect(popup.closed).toBe(false)
    expect(own.windows.place(ID)).toBe('here')
  })

  it('gets what a main window had unsent when it was opened by its address', async () => {
    const main = page(null)
    main.type('typed in the main window')
    const own = page(ID, new FakeWindow('', ADDRESS))
    await settle()
    expect(main.windows.place(ID)).toBe('away')
    expect(main.draft.text).toBe('')
    expect(own.draft.text).toBe('typed in the main window')
    expect(own.windows.place(ID)).toBe('here')
  })

  it('goes to a second window for the same chat, and the first one closes', async () => {
    const { main, own, popup } = await pair()
    own.type('from the first')
    const second = page(ID, new FakeWindow('', ADDRESS))
    await settle()
    expect(popup.closed).toBe(true)
    expect(second.draft.text).toBe('from the first')
    expect(second.windows.left).toBe(false)
    expect(main.windows.place(ID)).toBe('away')
  })
})

describe('a chat coming back', () => {
  it('returns with its draft on Bring back here', async () => {
    const { main, own, popup } = await pair('start')
    expect(own.draft.text).toBe('start')
    own.type('start and more')
    main.windows.bringBack(ID)
    expect(main.windows.place(ID)).toBe('asked')
    await settle()
    expect(popup.closed).toBe(true)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('start and more')
  })

  it('counts a window that does not answer as gone after two seconds', async () => {
    const { main, own } = await pair()
    server = 'saved long ago'
    own.stop()
    main.windows.bringBack(ID)
    await settle(1_900)
    expect(main.windows.place(ID)).toBe('asked')
    await settle(200)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('saved long ago')
  })

  it('stays in its window when the draft there could not be saved', async () => {
    const { main, own, popup } = await pair()
    own.type('keep me')
    serverDown = true
    main.windows.bringBack(ID)
    await settle(5_000)
    expect(popup.closed).toBe(false)
    expect(main.windows.place(ID)).toBe('away')
    expect(main.windows.notice).toContain('disk full')
    expect(own.windows.place(ID)).toBe('here')
    expect(own.draft.text).toBe('keep me')
    // And it can be tried again.
    serverDown = false
    main.windows.bringBack(ID)
    await settle()
    expect(main.draft.text).toBe('keep me')
  })

  it('stays in its window while a page beside it has unsaved work', async () => {
    const { main, own, popup } = await pair()
    own.beside.unsaved = true
    main.windows.bringBack(ID)
    await settle(5_000)
    own.windows.closeWindow()
    expect(popup.closed).toBe(false)
    expect(own.windows.left).toBe(false)
    expect(main.windows.place(ID)).toBe('away')
    expect(main.windows.notice).toContain('Save or discard')
  })

  it('returns when its window is closed, with the last words', async () => {
    const { main, own, popup } = await pair()
    own.type('last words')
    popup.close()
    await settle()
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('last words')
    // It comes back where it was; nothing moves there.
    expect(main.shown).toEqual([])
  })

  it('shows in the main window on Return to main window', async () => {
    const { main, own, popup } = await pair()
    own.type('half')
    void own.windows.returnToMain()
    await settle(1_000)
    expect(popup.closed).toBe(true)
    expect(main.shown).toEqual([{ kind: 'chat', id: ID }])
    expect(main.window.focus).toHaveBeenCalled()
    expect(main.draft.text).toBe('half')
  })

  it('becomes the main window where there is none', async () => {
    const own = page(ID, new FakeWindow('', ADDRESS))
    void own.windows.returnToMain()
    await settle(1_000)
    expect(own.became).toEqual([['#/', { kind: 'chat', id: ID }]])
  })

  it('says it is done in a window the browser will not close', async () => {
    const tab = new FakeWindow('', ADDRESS)
    tab.closable = false
    const main = page(null)
    const own = page(ID, tab)
    await settle()
    main.windows.bringBack(ID)
    await settle()
    expect(own.windows.left).toBe(true)
    expect(main.windows.place(ID)).toBe('here')
    // It answers for the chat no more.
    const late = page(null)
    await settle()
    expect(late.windows.place(ID)).toBe('here')
  })
})

describe('a message still on its way out', () => {
  it('comes along when it fails, and the chat waits for it', async () => {
    const { main, own, popup } = await pair()
    // The composer is empty already; the words are only in the send.
    own.type('')
    own.saved()
    const settled = own.send()
    main.windows.bringBack(ID)
    await settle(20_000)
    expect(popup.closed).toBe(false)
    expect(main.windows.place(ID)).toBe('asked')
    own.type('not sent after all')
    settled()
    await settle()
    expect(popup.closed).toBe(true)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('not sent after all')
  })

  it('goes along to the new window the same way', async () => {
    const main = page(null)
    const settled = main.send()
    const popup = openedFrom(main)
    await settle(1_000)
    expect(main.windows.place(ID)).toBe('opening')
    expect(popup.location.href).toBe('about:blank')
    main.type('not sent after all')
    settled()
    await settle()
    expect(popup.location.href).toBe(ADDRESS)
    expect(server).toBe('not sent after all')
  })

  it('keeps the chat where it is when it hangs', async () => {
    const { main, own, popup } = await pair()
    const settled = own.send()
    main.windows.bringBack(ID)
    await settle(SEND_WAIT_MS + 10)
    expect(popup.closed).toBe(false)
    expect(own.windows.place(ID)).toBe('here')
    expect(main.windows.place(ID)).toBe('away')
    expect(main.windows.notice).toContain('still being sent')
    settled()
  })

  it('reaches a window that already has the chat, however long it took', async () => {
    const main = page(null)
    const settled = main.send()
    const own = page(ID, new FakeWindow('', ADDRESS))
    own.type('typed meanwhile')
    own.saved()
    await settle(SEND_WAIT_MS + 5_000)
    main.type('not sent after all')
    settled()
    await settle()
    expect(own.draft.text).toBe('not sent after all\n\ntyped meanwhile')
    expect(main.draft.text).toBe('')
  })
})

describe('words nobody may lose', () => {
  it('a window where nobody typed writes nothing', async () => {
    server = 'hello'
    const writer = page(null)
    const reader = page(null)
    writer.type('hello and more')
    const own = page(ID, new FakeWindow('', ADDRESS))
    await settle()
    expect(reader.draft.text).toBe('')
    expect(own.draft.text).toBe('hello and more')
    expect(server).toBe('hello and more')
  })

  it('two windows that both had something are both kept', async () => {
    const one = page(null)
    const two = page(null)
    one.type('from one')
    two.type('from two')
    const own = page(ID, new FakeWindow('', ADDRESS))
    await settle()
    expect(own.draft.text.split('\n\n').sort()).toEqual([
      'from one',
      'from two',
    ])
  })

  it.each([
    ['at once', 0],
    ['before it hears that nobody waits any more', 1_000],
  ])(
    'a window that answers too late adds to what the main one wrote (%s)',
    async (_when, gap) => {
      const { main, own, popup } = await pair()
      own.type('from the stalled window')
      // Its events wait, as in a window the browser has stopped.
      const channel = [...channels].at(-1) as FakeChannel
      const { onmessage } = channel
      const waiting: { data: unknown }[] = []
      channel.onmessage = (event) => waiting.push(event)
      main.windows.bringBack(ID)
      await settle(2_010)
      expect(main.windows.place(ID)).toBe('here')
      main.type('from the main one')
      main.saved()
      channel.onmessage = onmessage
      for (const event of waiting) {
        onmessage?.(event)
        if (gap > 0) await settle(gap)
      }
      await settle(1_000)
      expect(popup.closed).toBe(true)
      expect(main.draft.text).toContain('from the stalled window')
      expect(main.draft.text).toContain('from the main one')
      expect(server).toBe(main.draft.text)
    },
  )

  it('a window overtaken while it gives the chat back saves nothing over it', async () => {
    const { main, own } = await pair()
    own.type('from the slow window')
    const settled = own.send()
    main.windows.bringBack(ID)
    await settle()
    new FakeChannel().postMessage({ type: 'taken', id: ID })
    await settle()
    expect(main.windows.place(ID)).toBe('here')
    main.type('from the main one')
    main.saved()
    settled()
    await settle(1_000)
    expect(main.draft.text).toContain('from the slow window')
    expect(main.draft.text).toContain('from the main one')
  })

  it('a window that hears so late, and finds nobody, stays', async () => {
    const { main, own, popup } = await pair('mine')
    main.windows.bringBack(ID)
    main.stop()
    own.type('mine and more')
    const late = [...channels].at(-1)
    late?.onmessage?.({ data: { type: 'taken', id: ID } })
    await settle(2_000)
    expect(popup.closed).toBe(false)
    expect(own.windows.place(ID)).toBe('here')
    expect(own.draft.text).toBe('mine and more')
  })

  it('a reload during a slow save still shows the last words', async () => {
    const { main, own, popup } = await pair()
    own.type('last words')
    let release = () => {}
    heldSave = new Promise((resolve) => {
      release = resolve
    })
    popup.dispatchEvent(new Event('pagehide'))
    own.stop()
    await settle()
    const reloaded = page(ID, new FakeWindow(popup.name, ADDRESS))
    await settle()
    expect(reloaded.draft.text).toBe('')
    release()
    await settle()
    expect(reloaded.draft.text).toBe('last words')
    expect(main.windows.place(ID)).toBe('away')
  })
})

describe('a window that is slow to give the chat back', () => {
  /** Resolves after `ms`, as an upload or a save does. */
  const lasting = (ms: number) =>
    new Promise<void>((resolve) => setTimeout(resolve, ms))

  it('has as long as everything it waits for', async () => {
    const { main, own } = await pair()
    own.type('last words')
    const settled = own.send()
    // Each of them just within what it may take.
    own.uploads.set(ID, lasting(SEND_WAIT_MS * 2 - 2_000))
    own.saves.set(ID, lasting(SEND_WAIT_MS * 3 - 4_000))
    main.windows.bringBack(ID)
    await settle(SEND_WAIT_MS - 1_000)
    settled()
    await settle(SEND_WAIT_MS * 2 - 4_000)
    heldSave = lasting(9_000)
    expect(main.windows.place(ID)).toBe('asked')
    await settle(15_000)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('last words')
  })

  it('saves nothing once the main window went on without it', async () => {
    const { main, own } = await pair()
    own.type('from the slow window')
    // Past the sends already, waiting for a save that runs.
    own.saves.set(ID, lasting(5_000))
    main.windows.bringBack(ID)
    await settle(1_000)
    new FakeChannel().postMessage({ type: 'taken', id: ID })
    await settle()
    main.type('from the main one')
    main.saved()
    await settle(4_100)
    expect(server).toBe('from the main one')
    await settle(1_000)
    expect(main.draft.text).toContain('from the slow window')
    expect(main.draft.text).toContain('from the main one')
  })

  it('reads again what a main window wrote and saved before it woke up', async () => {
    server = 'old'
    const tab = new FakeWindow('', ADDRESS)
    const own = page(ID, tab)
    // Its events wait, and the main window starts without an answer.
    const channel = [...channels].at(-1) as FakeChannel
    const { onmessage } = channel
    const waiting: { data: unknown }[] = []
    channel.onmessage = (event) => waiting.push(event)
    const main = page(null)
    await settle(1_010)
    expect(main.windows.place(ID)).toBe('here')
    main.type('new')
    main.saved()
    channel.onmessage = onmessage
    for (const event of waiting) onmessage?.(event)
    await settle()
    expect(main.windows.place(ID)).toBe('away')
    expect(own.draft.text).toBe('new')
  })
})

describe('when something goes wrong on the way back', () => {
  it('a window that crashed while giving back is gone in the end', async () => {
    const { main, own } = await pair()
    server = 'saved'
    const settled = own.send()
    main.windows.bringBack(ID)
    await settle()
    own.stop()
    settled()
    await settle(GIVING_BACK_MS - 1_000)
    expect(main.windows.place(ID)).toBe('asked')
    await settle(1_100)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('saved')
  })

  it('a file changed during the save keeps the window, and its draft', async () => {
    const { main, own, popup } = await pair()
    own.type('mine')
    let release = () => {}
    heldSave = new Promise((resolve) => {
      release = resolve
    })
    main.windows.bringBack(ID)
    await settle()
    own.beside.unsaved = true
    release()
    await settle()
    expect(popup.closed).toBe(false)
    expect(own.windows.place(ID)).toBe('here')
    expect(own.draft.text).toBe('mine')
    expect(main.windows.place(ID)).toBe('away')
    expect(main.windows.notice).toContain('Save or discard')
    // Not stuck: it goes once the file is saved.
    own.beside.unsaved = false
    void own.windows.returnToMain()
    await settle(1_000)
    expect(popup.closed).toBe(true)
  })

  it('a second window gives way to a first one that has to stay', async () => {
    const { main, own, popup } = await pair()
    own.beside.unsaved = true
    const second = page(ID, new FakeWindow('', ADDRESS))
    second.type('from the second')
    await settle()
    expect(popup.closed).toBe(false)
    expect(second.window.closed).toBe(true)
    expect(own.windows.place(ID)).toBe('here')
    expect(own.draft.text).toBe('from the second')
    expect(main.windows.place(ID)).toBe('away')
    // The main window follows the one that is left.
    own.beside.unsaved = false
    popup.close()
    await settle()
    expect(main.windows.place(ID)).toBe('here')
  })
})

describe('a main window that starts while the chat is in its own', () => {
  it('never has the chat to itself, not even before anybody answers', async () => {
    const { main } = await pair()
    main.stop()
    const late = page(null)
    // Nothing awaited: this is what the page draws first.
    expect(late.windows.place(ID)).toBe('moving')
    expect(late.windows.place('another')).toBe('here')
    await settle()
    expect(late.windows.place(ID)).toBe('away')
  })

  it('has it after a second when that window crashed, and right away next time', async () => {
    const { own } = await pair()
    own.stop()
    const late = page(null)
    await settle(1_010)
    expect(late.windows.place(ID)).toBe('here')
    expect(page(null).windows.place(ID)).toBe('here')
  })

  it('has it right away once the window was closed', async () => {
    const { popup } = await pair()
    popup.close()
    await settle()
    expect(page(null).windows.place(ID)).toBe('here')
  })
})

describe('smaller things', () => {
  it('ignores a second click while the window is on its way', async () => {
    const main = page(null)
    openedFrom(main)
    main.windows.open(ID)
    await settle()
    expect(main.window.open).toHaveBeenCalledOnce()
  })

  it('gives up a window that shows nothing for half a minute', async () => {
    const main = page(null)
    main.type('mine')
    const popup = openedFrom(main)
    await settle(29_000)
    expect(main.windows.place(ID)).toBe('opening')
    await settle(2_000)
    expect(popup.closed).toBe(true)
    expect(main.windows.place(ID)).toBe('here')
    expect(main.draft.text).toBe('mine')
    expect(main.windows.notice).toContain('did not open')
  })

  it('takes its name off a window that is done', async () => {
    const { main, popup } = await pair()
    popup.closable = false
    main.windows.bringBack(ID)
    await settle()
    expect(popup.name).toBe('')
  })

  it('reloads when it comes back from the page cache', async () => {
    const { popup } = await pair()
    popup.dispatchEvent(
      Object.assign(new Event('pageshow'), { persisted: false }),
    )
    expect(popup.reload).not.toHaveBeenCalled()
    popup.dispatchEvent(
      Object.assign(new Event('pageshow'), { persisted: true }),
    )
    expect(popup.reload).toHaveBeenCalledOnce()
  })

  it('brings a chat that has its own window to the front, for a link too', async () => {
    const { popup } = await pair()
    const other = page('b', new FakeWindow('', 'http://ade.test/#/chat/b'))
    await settle()
    other.window.open.mockReturnValue(popup)
    void other.windows.goTo({ kind: 'chat', id: ID })
    await settle(1_000)
    expect(popup.focus).toHaveBeenCalledOnce()
    expect(other.became).toEqual([])
  })

  it('leaves a chat to the window that took it again during take-back', async () => {
    const { main, popup } = await pair()
    let release = () => {}
    heldSave = new Promise((resolve) => {
      release = resolve
    })
    const own = [...pages].length
    expect(own).toBeGreaterThan(0)
    popup.close()
    const again = page(ID, new FakeWindow('', ADDRESS))
    release()
    await settle()
    expect(main.windows.place(ID)).toBe('away')
    expect(again.windows.place(ID)).toBe('here')
  })

  it('shows only what makes sense', async () => {
    const { main } = await pair()
    const channel = [...channels][0] as FakeChannel
    const sent: { type: string; from?: string }[] = []
    const tap = new FakeChannel()
    tap.onmessage = ({ data }) => sent.push(data as never)
    tap.postMessage({ type: 'who-is-main', from: 'tap' })
    await settle()
    const to = sent.find((m) => m.type === 'main')?.from
    for (const target of [null, 'x', { kind: 'screen', screen: 'nowhere' }])
      channel.onmessage?.({ data: { type: 'show', to, target } })
    expect(main.shown).toEqual([])
    const target = { kind: 'screen', screen: 'workers', search: 'shell' }
    channel.onmessage?.({ data: { type: 'show', to, target } })
    expect(main.shown).toEqual([target])
  })

  it('brings only the chosen main window to the front', async () => {
    const { main, own } = await pair()
    const other = page(null)
    await settle()
    other.window.dispatchEvent(new Event('focus'))
    void own.windows.goTo({ kind: 'chat', id: 'x' })
    await settle(1_000)
    expect(other.shown).toEqual([{ kind: 'chat', id: 'x' }])
    expect(main.window.focus).not.toHaveBeenCalled()
    await settle(10)
    main.window.dispatchEvent(new Event('focus'))
    void own.windows.goTo({ kind: 'chat', id: 'y' })
    await settle(1_000)
    // Itself, and the window it opened.
    expect(main.window.focus).toHaveBeenCalledTimes(2)
  })
})

describe('what belongs in the main window', () => {
  it('opens in the main window used last, and this one stays', async () => {
    const { main, own, popup } = await pair()
    const other = page(null)
    await settle(10)
    main.window.dispatchEvent(new Event('focus'))
    void own.windows.goTo({ kind: 'chat', id: 'other' })
    void settle(1_000)
    await settle(1_000)
    expect(main.shown).toEqual([{ kind: 'chat', id: 'other' }])
    expect(other.shown).toEqual([])
    expect(popup.closed).toBe(false)
    expect(own.became).toEqual([])
  })

  it('opens here with no main window: a chat and a dialog in place, a page beside', async () => {
    const own = page(ID, new FakeWindow('', ADDRESS))
    own.type('mine')
    void own.windows.goTo({ kind: 'screen', screen: 'workers' })
    await settle(1_000)
    expect(own.shown).toEqual([{ kind: 'screen', screen: 'workers' }])
    expect(own.became).toEqual([])
    void own.windows.goTo({ kind: 'chat', id: 'x/y' })
    await settle(1_000)
    expect(own.became).toEqual([['#/chat/x%2Fy', undefined]])
    expect(server).toBe('mine')

    const second = page('b', new FakeWindow('', 'http://ade.test/#/chat/b'))
    void second.windows.goTo({ kind: 'dialog', dialog: 'new-chat' })
    await settle(1_000)
    expect(second.became).toEqual([
      ['#/', { kind: 'dialog', dialog: 'new-chat' }],
    ])
  })

  it('does not leave a draft behind that could not be saved', async () => {
    const own = page(ID, new FakeWindow('', ADDRESS))
    own.type('mine')
    serverDown = true
    void own.windows.goTo({ kind: 'chat', id: 'other' })
    await settle(1_000)
    expect(own.became).toEqual([])
    expect(own.draft.text).toBe('mine')
    expect(own.windows.notice).toContain('disk full')
  })

  it('works alone where windows cannot talk to each other', async () => {
    const own = page(ID, new FakeWindow('', ADDRESS), { channel: false })
    void own.windows.goTo({ kind: 'chat', id: 'other' })
    await settle(1_000)
    expect(own.became).toEqual([['#/chat/other', undefined]])
  })
})
