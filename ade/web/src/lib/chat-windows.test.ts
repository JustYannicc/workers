import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { UnsavedDraft } from '@/hooks/lib/draft-handover'
import type { ChatWindowTarget } from './chat-window-target'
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

/** The session's draft on the server, and whether it takes a save. */
let server = ''
let serverDown = false

class FakeWindow extends EventTarget {
  closed = false
  closable = true
  opener: FakeWindow | null = null
  focus = vi.fn()
  reload = vi.fn()
  screen = { availWidth: 1440, availHeight: 900 }
  document = { hasFocus: () => false }
  setTimeout = setTimeout
  clearTimeout = clearTimeout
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

/** A page of the app: its windows, and a composer that holds a draft. */
function page(
  own: string | null,
  browserWindow = new FakeWindow('', 'http://ade.test/?x=1#/'),
  { channel = true } = {},
) {
  const shown: ChatWindowTarget[] = []
  const became: [string, ChatWindowTarget | undefined][] = []
  const draft = { text: '', saved: true }
  const beside = { unsaved: false }
  const windows = new ChatWindows({
    own,
    window: browserWindow as unknown as Window,
    openChannel: () =>
      channel ? (new FakeChannel() as unknown as BroadcastChannel) : null,
    become: (hash, next) => became.push([hash, next]),
  })
  const save = () => {
    if (serverDown) throw new Error('disk full')
    server = draft.text
    draft.saved = true
  }
  const stop = windows.start({
    show: (target) => shown.push(target),
    handOverDraft: async () => {
      const had = !draft.saved
      if (had) save()
      draft.text = ''
      return had
    },
    takeBackDraft: async (_id, unsaved?: UnsavedDraft) => {
      if (!draft.saved) return
      if (unsaved) server = unsaved.text
      draft.text = server
    },
    unsavedDraft: () => (draft.saved ? null : { text: draft.text }),
    hasUnsavedWork: () => beside.unsaved,
  })
  pages.push(stop)
  const type = (text: string) => Object.assign(draft, { text, saved: false })
  return {
    windows,
    shown,
    became,
    draft,
    beside,
    type,
    stop,
    window: browserWindow,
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
const settle = (ms = 0) => vi.advanceTimersByTimeAsync(ms)

beforeEach(() => {
  vi.useFakeTimers()
  channels.clear()
  server = ''
  serverDown = false
  vi.stubGlobal('window', { localStorage: { getItem: () => null } })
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
  await own.windows.subscribe(() => {})
  own.draft.text = server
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
