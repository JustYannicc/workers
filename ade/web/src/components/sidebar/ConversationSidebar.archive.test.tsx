// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ArchivedConversations } from '@/hooks/use-archived-conversations'
import { CHAT_LIST_ARRANGEMENT_KEY } from '@/lib/chat-list-arrangement'
import type { Conversation } from '@/types/chat'
import { ConversationSidebar } from './ConversationSidebar'

const chat = (id: string, extra: Partial<Conversation> = {}): Conversation => ({
  id,
  title: id,
  model: null,
  messages: [],
  createdAt: 1,
  updatedAt: 1,
  ...extra,
})

let root: Root
let host: HTMLElement
let archive: ArchivedConversations

function render(conversations: Conversation[], now = archive) {
  archive = now
  act(() =>
    root.render(
      <TooltipProvider>
        <ConversationSidebar
          conversations={conversations}
          archive={archive}
          activeId={null}
          onSelect={vi.fn()}
          onRename={vi.fn()}
          onRemove={vi.fn()}
        />
      </TooltipProvider>,
    ),
  )
}

const row = (title: string) =>
  host.querySelector<HTMLElement>(`[aria-label="open ${title}"]`)
const header = () =>
  [...host.querySelectorAll<HTMLElement>('.conversation-group-header')].find(
    (h) => h.textContent?.startsWith('Archived'),
  )
const click = (el: Element | null | undefined) =>
  act(async () => void (el as HTMLElement | null)?.click())
const button = (name: string, within: ParentNode = document) =>
  [...within.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === name || b.textContent === name,
  )
/** The entry in a row's menu, opened by a right-click. */
async function menuEntry(title: string) {
  await act(async () => {
    row(title)?.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
    )
  })
  return [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
    (item) => item.textContent?.startsWith('Archive'),
  )
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  archive = {
    available: true,
    chats: [],
    hasMore: false,
    loading: false,
    failed: false,
    load: vi.fn(),
    set: vi.fn(async (_id: string, archived: boolean) => ({ archived })),
  }
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
  localStorage.clear()
  vi.unstubAllGlobals()
})

describe('the Archived section', () => {
  it('holds the engine’s archive, the last one first, and then what was filed here', async () => {
    localStorage.setItem(
      CHAT_LIST_ARRANGEMENT_KEY,
      JSON.stringify({ archivedChats: ['filed', 'both'] }),
    )
    render([chat('open'), chat('filed')], {
      ...archive,
      chats: [chat('newest'), chat('both'), chat('older')],
    })
    expect(header()?.textContent).toBe('Archived4')
    expect(row('newest')).toBeNull()
    await click(header())
    const shown = [...host.querySelectorAll('[data-conversation-id]')].map(
      (r) => r.getAttribute('data-conversation-id'),
    )
    expect(shown).toEqual(['open', 'newest', 'both', 'older', 'filed'])
  })

  it('counts what was read, and reads on when asked', async () => {
    const load = vi.fn()
    render([chat('open')], {
      ...archive,
      chats: [chat('a')],
      hasMore: true,
      load,
    })
    expect(header()?.textContent).toBe('Archived1+')
    await click(header())
    await click(button('Show more archived chats'))
    expect(load).toHaveBeenCalledOnce()
  })

  it('says that it could not be read, and tries again', async () => {
    const load = vi.fn()
    render([chat('open')], { ...archive, failed: true, load })
    expect(header()?.textContent).toBe('Archived')
    await click(header())
    await click(button('Archived chats could not be read. Try again'))
    expect(load).toHaveBeenCalledOnce()
    expect(row('open')).not.toBeNull()
  })

  it('says folded that a chat in it waits for the person', () => {
    render([chat('open')], {
      ...archive,
      chats: [chat('a', { needsYou: 'approval' }), chat('b')],
    })
    expect(header()?.textContent).toContain('1 waits for you')
  })
})

describe('archiving from the list', () => {
  it('is not offered while the chat or its sub-agent works', async () => {
    render([
      chat('main'),
      chat('helper', { parentId: 'main', status: 'working' }),
    ])
    expect(button('archive main')).toBeUndefined()
    const entry = await menuEntry('main')
    expect(entry?.textContent).toBe('ArchiveStill working')
    expect(entry?.getAttribute('aria-disabled')).toBe('true')
  })

  it('asks first when the chat waits for the person', async () => {
    render([chat('main', { status: 'working', needsYou: 'approval' })])
    await click(button('archive main'))
    expect(archive.set).not.toHaveBeenCalled()
    const dialog = document.querySelector('[role="alertdialog"]')
    expect(dialog?.textContent).toContain('“main” asks for an answer')
    await click(button('Archive', dialog as Element))
    expect(archive.set).toHaveBeenCalledExactlyOnceWith('main', true)
  })

  it('says that a sub-agent on its own goes with its main chat', async () => {
    render([chat('alone', { parentId: 'further down' })])
    expect(button('archive alone')).toBeUndefined()
    const entry = await menuEntry('alone')
    expect(entry?.textContent).toBe('ArchiveGoes with its main chat')
  })

  it('works as before where the engine keeps no archive', async () => {
    const set = vi.fn(async () => null)
    render([chat('main', { status: 'working' })], {
      ...archive,
      available: false,
      set,
    })
    await click(button('archive main'))
    expect(header()?.textContent).toBe('Archived1')
    expect(localStorage.getItem(CHAT_LIST_ARRANGEMENT_KEY)).toContain('main')
  })
})
