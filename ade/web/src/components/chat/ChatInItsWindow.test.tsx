// @vitest-environment jsdom
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { ConversationRow } from '@/components/sidebar/ConversationRow'
import { CHAT_LIST_ARRANGEMENT_KEY } from '@/lib/chat-list-arrangement'
import type { ChatWindowTarget } from '@/lib/chat-window-target'
import { ChatWindows } from '@/lib/chat-windows'
import {
  ChatWindowsProvider,
  useChatWindowEntry,
} from '@/lib/chat-windows-context'
import type { Conversation } from '@/types/chat'
import { ChatUnlessInItsWindow, ChatWindowNotice } from './ChatInItsWindow'
import { ChatWindowStatus } from './ChatWindowStatus'

const mocks = vi.hoisted(() => ({ store: {} as Record<string, unknown> }))
vi.mock('@/lib/conversations-context', () => ({
  useConversationsCtx: () => mocks.store,
}))

class FakeChannel {
  static all = new Set<FakeChannel>()
  onmessage: ((event: { data: unknown }) => void) | null = null
  constructor() {
    FakeChannel.all.add(this)
  }
  postMessage(data: unknown) {
    for (const other of FakeChannel.all)
      if (other !== this) other.onmessage?.({ data })
  }
  close() {
    FakeChannel.all.delete(this)
  }
}

const chat = (over: Partial<Conversation> = {}): Conversation => ({
  id: 's_1',
  title: 'Fix the login page',
  model: null,
  messages: [],
  hydrated: true,
  createdAt: 1,
  updatedAt: 1,
  ...over,
})

let host: HTMLElement
let root: Root
/** The media queries that match. */
let media: (query: string) => boolean

function chatWindows(own: string | null) {
  return new ChatWindows({
    own,
    window,
    openChannel: () => new FakeChannel() as unknown as BroadcastChannel,
    become: vi.fn(),
  })
}
const drafts = {
  openConversation: vi.fn(),
  settleDraft: vi.fn(async () => {}),
  handOverDraft: vi.fn(async () => {}),
  passOnDraft: vi.fn(async () => ({ changed: false })),
  takeBackDraft: vi.fn(async () => {}),
  unsavedDraft: () => null,
}

async function show(
  windows: ChatWindows,
  children: ReactNode,
  onShow?: (target: ChatWindowTarget) => void,
) {
  await act(async () =>
    root.render(
      <TooltipProvider>
        <ChatWindowsProvider windows={windows} store={drafts} onShow={onShow}>
          {children}
        </ChatWindowsProvider>
      </TooltipProvider>,
    ),
  )
}
const button = (label: string) => {
  const found = [...document.querySelectorAll('button')].find(
    (candidate) => candidate.textContent === label,
  )
  if (!found) throw new Error(`no "${label}" button`)
  return found
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('BroadcastChannel', FakeChannel)
  media = () => false
  vi.stubGlobal('matchMedia', (query: string) =>
    Object.assign(new EventTarget(), { matches: media(query) }),
  )
  localStorage.clear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  FakeChannel.all.clear()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('where a chat in its own window would be', () => {
  const place = (
    <ChatUnlessInItsWindow conversation={chat()}>
      <textarea aria-label="composer" />
    </ChatUnlessInItsWindow>
  )

  it('says so without mounting the chat, and gives it back', async () => {
    const main = chatWindows(null)
    await show(main, place)
    expect(host.querySelector('textarea')).not.toBeNull()

    const other = new FakeChannel()
    await act(async () =>
      other.postMessage({ type: 'start', id: 's_1', from: 'w2' }),
    )
    expect(host.textContent).toContain('This chat is in its own window')
    expect(host.querySelector('textarea')).toBeNull()

    const asked = vi.fn()
    other.onmessage = ({ data }) => asked(data)
    await act(async () => button('Bring back here').click())
    expect(asked).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'give-back', id: 's_1' }),
    )
    expect(button('Bring back here').disabled).toBe(true)
    expect(host.textContent).toContain('This chat is on its way back')
    await act(async () =>
      other.postMessage({ type: 'gone', id: 's_1', from: 'w2' }),
    )
    expect(host.querySelector('textarea')).not.toBeNull()
  })

  it('brings the window to the front', async () => {
    const main = chatWindows(null)
    await show(main, place)
    await act(async () =>
      new FakeChannel().postMessage({ type: 'start', id: 's_1', from: 'w2' }),
    )
    const focus = vi.fn()
    vi.spyOn(window, 'open').mockReturnValue({
      focus,
      location: { hash: '#/chat/s_1' },
    } as unknown as Window)
    await act(async () => button('Show window').click())
    expect(focus).toHaveBeenCalledOnce()
  })
})

describe('the menu entry', () => {
  function Entry({ conversation }: { conversation: Conversation }) {
    const entry = useChatWindowEntry(conversation)
    return (
      <output>
        {entry
          ? `${entry.label}|${entry.disabled ?? false}|${entry.hint ?? ''}`
          : 'none'}
      </output>
    )
  }
  const entry = async (own: string | null, conversation = chat()) => {
    await show(
      chatWindows(own),
      <Entry key={`${own}`} conversation={conversation} />,
    )
    return host.querySelector('output')?.textContent
  }

  it('opens a chat, and leads back from its own window', async () => {
    expect(await entry(null)).toBe('Open in its own window|false|')
    expect(await entry('s_1')).toBe('Return to main window|false|')
    expect(await entry('other')).toBe('Open in its own window|false|')
  })

  it('is greyed out for a chat nobody has sent anything in', async () => {
    expect(await entry(null, chat({ draft: true }))).toBe(
      'Open in its own window|true|Send a message first',
    )
  })

  it('is not there on a phone, upright or sideways', async () => {
    media = (query) => query === '(max-width: 639px)'
    expect(await entry(null)).toBe('none')
    media = (query) => query.includes('(hover: none)')
    expect(await entry('other')).toBe('none')
  })

  it('is not there where windows cannot talk to each other', async () => {
    const windows = chatWindows(null)
    vi.stubGlobal('BroadcastChannel', undefined)
    await show(windows, <Entry conversation={chat()} />)
    expect(host.querySelector('output')?.textContent).toBe('none')
  })

  it('is the same one until something about it changes', async () => {
    const seen: unknown[] = []
    function Seen({ conversation }: { conversation: Conversation }) {
      seen.push(useChatWindowEntry(conversation))
      return null
    }
    const windows = chatWindows(null)
    await show(windows, <Seen conversation={chat({ draft: true })} />)
    await show(windows, <Seen conversation={chat({ draft: true })} />)
    expect(seen.length).toBeGreaterThan(1)
    expect(new Set(seen).size).toBe(1)
    await show(windows, <Seen conversation={chat()} />)
    expect(new Set(seen).size).toBe(2)
  })

  it('is in the menu of a chat row', async () => {
    const windows = chatWindows(null)
    const open = vi.spyOn(windows, 'open').mockImplementation(() => {})
    await show(
      windows,
      <ConversationRow
        conversation={chat()}
        active={false}
        onSelect={vi.fn()}
        onRename={vi.fn()}
        onRemove={vi.fn()}
      />,
    )
    const trigger = host.querySelector<HTMLButtonElement>(
      'button[aria-label^="more actions"]',
    )
    await act(async () => trigger?.click())
    const item = [...document.querySelectorAll('[role="menuitem"]')].find(
      (candidate) => candidate.textContent === 'Open in its own window',
    ) as HTMLElement | undefined
    await act(async () => item?.click())
    expect(open).toHaveBeenCalledWith('s_1')
  })
})

describe("in a chat's own window", () => {
  const store = (over: Record<string, unknown> = {}) => {
    mocks.store = {
      conversations: [chat()],
      conversationRecords: [chat()],
      activeId: 's_1',
      select: vi.fn(),
      missingConversationIds: new Set(),
      ...over,
    }
  }
  const status = async (windows = chatWindows('s_1')) => {
    await show(windows, <ChatWindowStatus sessionId="s_1" windows={windows} />)
    return host.querySelector('[data-chat-window-gone]')?.textContent
  }

  it("has the chat's name as its title, also after a rename", async () => {
    store()
    const windows = chatWindows('s_1')
    expect(await status(windows)).toBeUndefined()
    expect(document.title).toBe('Fix the login page')
    store({ conversationRecords: [chat({ title: 'Login, done' })] })
    await status(windows)
    expect(document.title).toBe('Login, done')
  })

  it('stays on its chat when a new one is started beside it', async () => {
    store({ activeId: 'console-new' })
    await status()
    expect(mocks.store.select).toHaveBeenCalledWith('s_1')
  })

  it('says that the chat was archived, on the engine or in the list', async () => {
    store({ conversations: [] })
    expect(await status()).toContain('This chat was archived.')
    store()
    localStorage.setItem(
      CHAT_LIST_ARRANGEMENT_KEY,
      JSON.stringify({ archivedChats: ['s_1'] }),
    )
    await act(async () => root.render(null))
    expect(await status()).toContain('This chat was archived.')
  })

  it('says that the chat was deleted, and closes', async () => {
    store()
    const windows = chatWindows('s_1')
    await status(windows)
    store({
      conversations: [],
      conversationRecords: [],
      missingConversationIds: new Set(['s_1']),
    })
    expect(await status(windows)).toContain('This chat was deleted.')

    const close = vi.spyOn(window, 'close').mockImplementation(() => {})
    await act(async () => button('Close window').click())
    expect(close).toHaveBeenCalledOnce()
    // Still open: a tab the browser won't let a page close.
    expect(host.textContent).toContain('This window is done.')
  })

  it('says that there is no chat at an address that never had one', async () => {
    store({
      conversations: [],
      conversationRecords: [],
      missingConversationIds: new Set(['s_1']),
    })
    expect(await status()).toContain('There is no chat at this address.')
  })
})

it('shows what went wrong until it is dismissed', async () => {
  const windows = chatWindows(null)
  await show(windows, <ChatWindowNotice windows={windows} />)
  vi.spyOn(window, 'open').mockReturnValue(null)
  await act(async () => windows.open('s_1'))
  expect(host.querySelector('[role="alert"]')?.textContent).toContain(
    'Your browser blocked the window.',
  )
  await act(async () =>
    host
      .querySelector<HTMLButtonElement>('button[aria-label="Dismiss"]')
      ?.click(),
  )
  expect(host.querySelector('[role="alert"]')?.textContent).toBe('')
})

it('hands on what another window sent here', async () => {
  const onShow = vi.fn()
  const main = chatWindows(null)
  await show(main, null, onShow)
  const other = new FakeChannel()
  let id = ''
  other.onmessage = ({ data }) => {
    const message = data as { type: string; from: string }
    if (message.type === 'main') id = message.from
  }
  other.postMessage({ type: 'who-is-main', from: 'w2' })
  const target = { kind: 'screen', screen: 'workers' }
  other.postMessage({ type: 'show', to: id, target })
  expect(onShow).toHaveBeenCalledWith(target)
  other.postMessage({
    type: 'show',
    to: id,
    target: { kind: 'chat', id: 'other' },
  })
  expect(drafts.openConversation).toHaveBeenCalledWith('other')
  other.postMessage({ type: 'show', to: 'somebody else', target })
  expect(onShow).toHaveBeenCalledOnce()
})
