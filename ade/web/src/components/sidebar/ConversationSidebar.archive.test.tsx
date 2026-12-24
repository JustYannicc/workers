// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { ArchivedConversations } from '@/hooks/use-archived-conversations'
import { CHAT_LIST_ARRANGEMENT_KEY } from '@/lib/chat-list-arrangement'
import { tellListFailure } from '@/lib/list-failure'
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
async function menuEntry(title: string, name = 'Archive') {
  await act(async () => {
    row(title)?.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true }),
    )
  })
  return [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
    (item) => item.textContent?.startsWith(name),
  )
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  archive = {
    available: true,
    chats: [],
    below: [],
    hasMore: false,
    loading: false,
    failed: false,
    load: vi.fn(),
    set: vi.fn(async (_id: string, archived: boolean) => ({ archived })),
    bringBack: vi.fn(async () => []),
  }
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => {
    root.unmount()
    tellListFailure(null)
  })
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

  it('has its header in a list that isn’t grouped, too', async () => {
    localStorage.setItem('iii-chat-grouping-chosen', '1')
    localStorage.setItem('iii-chat-list-view', '{"grouping":"none"}')
    render([chat('open')], { ...archive, chats: [chat('a')] })
    expect(header()?.textContent).toBe('Archived1')
    await click(header())
    expect(row('a')).not.toBeNull()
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

  it('keeps the keyboard at its end once the last page is in', async () => {
    const open = [chat('open')]
    render(open, { ...archive, chats: [chat('a')], hasMore: true })
    await click(header())
    button('Show more archived chats')?.focus()
    await click(button('Show more archived chats'))
    render(open, { ...archive, chats: [chat('a'), chat('b')], hasMore: false })
    expect(document.activeElement?.textContent).toBe('No more archived chats')
  })

  it('shows a sub-agent under its chat, and says folded that it asks', async () => {
    render([chat('open')], {
      ...archive,
      chats: [chat('a')],
      below: [chat('helper', { parentId: 'a', needsYou: 'question' })],
    })
    expect(header()?.textContent).toContain('1 waits for you')
    expect(row('helper')).toBeNull()
    await click(header())
    expect(row('a')).not.toBeNull()
    expect(row('helper')).not.toBeNull()
  })

  it('does not say so of a side chat that has no row there', () => {
    render([chat('open')], {
      ...archive,
      chats: [chat('a')],
      below: [
        chat('side', {
          needsYou: 'question',
          sessionMetadata: { side_chat_of: 'not held' },
        }),
      ],
    })
    expect(header()?.textContent).toBe('Archived1')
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

  it('counts work in its side chat, which has no row of its own', () => {
    const sessionMetadata = { side_chat_of: 'main' }
    render([chat('main'), chat('side', { status: 'working', sessionMetadata })])
    expect(row('side')).toBeNull()
    expect(button('archive main')).toBeUndefined()
  })

  it('does not guess before the engine has said what it can do', async () => {
    const asks = chat('asks', { status: 'working', needsYou: 'approval' })
    render([chat('works', { status: 'working' }), asks], {
      ...archive,
      available: undefined,
    })
    expect(button('archive works')).toBeUndefined()
    await click(button('archive asks'))
    expect(archive.set).not.toHaveBeenCalled()
    expect(document.querySelector('[role="alertdialog"]')).not.toBeNull()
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

describe('chats archived only in this browser', () => {
  /** An engine that keeps what it is told, and a list that follows it. */
  function engine(chats: Conversation[], archivedThere: string[] = []) {
    const there = new Map(archivedThere.map((id) => [id, 1]))
    const calls: string[] = []
    const refuses = new Set<string>()
    const show = () =>
      render(
        chats.filter((c) => !there.has(c.id)),
        {
          ...archive,
          chats: chats
            .filter((c) => there.has(c.id))
            .map((c) => ({ ...c, sessionMetadata: { archived_at: 1 } })),
          set,
          bringBack,
        },
      )
    /** Set, a call waits until the test lets it go. */
    const gate = {
      closed: false,
      open: [] as (() => void)[],
      answer: undefined as boolean | undefined,
    }
    const set = async (id: string, archived: boolean) => {
      calls.push(`${archived ? 'archive' : 'unarchive'} ${id}`)
      if (gate.closed)
        await new Promise<void>((resolve) => gate.open.push(resolve))
      if (gate.answer !== undefined) return { archived: gate.answer }
      if (refuses.has(calls.at(-1) as string))
        return { archived: !archived, error: new Error('offline') }
      if (archived) there.set(id, 1)
      else there.delete(id)
      show()
      return { archived }
    }
    const bringBack = async (ids: readonly string[]) => {
      const still: string[] = []
      for (const id of ids) if ((await set(id, false)).archived) still.push(id)
      return still
    }
    return { calls, gate, refuses, show, there }
  }
  const file = (...ids: string[]) =>
    localStorage.setItem(
      CHAT_LIST_ARRANGEMENT_KEY,
      JSON.stringify({ archivedChats: ids }),
    )
  const filed = () =>
    JSON.parse(localStorage.getItem(CHAT_LIST_ARRANGEMENT_KEY) ?? '{}')
      .archivedChats
  const line = () =>
    [...host.querySelectorAll('p')].find((p) =>
      p.textContent?.includes('only in this browser'),
    )?.textContent
  const everywhere = async () => {
    await click(button('Archive everywhere'))
    const dialog = document.querySelector('[role="alertdialog"]')
    if (!dialog) throw new Error('nothing was asked')
    return dialog
  }
  const settle = () =>
    act(async () => new Promise((resolve) => setTimeout(resolve, 10)))

  it('counts what is there, once, and moves nothing by itself', async () => {
    file('a', 'gone', 'b', 'there', 'child')
    const { calls, show } = engine(
      [
        chat('open'),
        chat('a'),
        chat('b'),
        chat('there'),
        chat('child', { parentId: 'further down' }),
      ],
      ['there'],
    )
    show()
    await click(header())
    expect(line()).toBe('2 chats are archived only in this browser.')
    expect(
      host.querySelectorAll('[data-conversation-id="there"]'),
    ).toHaveLength(1)
    // The engine has that one: its entry here is done with.
    expect(filed()).toEqual(['a', 'gone', 'b', 'child'])
    expect(calls).toEqual([])
  })

  it('asks, then archives them one after the other, and undo takes it back', async () => {
    file('a', 'busy', 'b')
    const { calls, show, there } = engine([
      chat('open'),
      chat('a'),
      chat('b'),
      chat('busy', { status: 'working' }),
    ])
    show()
    await click(header())
    const dialog = await everywhere()
    expect(calls).toEqual([])
    expect(dialog.textContent).toContain('Archive 2 chats everywhere?')
    expect(dialog.textContent).toContain('ends after a minute')
    expect(dialog.textContent).toContain('1 chat works or waits for you')
    await click(button('Archive 2 chats', dialog))
    await settle()
    expect(calls).toEqual(['archive a', 'archive b'])
    expect(filed()).toEqual(['busy'])
    expect(line()).toBe('1 chat is archived only in this browser.')
    await click(button('Undo'))
    await settle()
    expect([...there.keys()]).toEqual([])
    expect(filed()).toEqual(['a', 'b', 'busy'])
    expect(line()).toBe('3 chats are archived only in this browser.')
  })

  it('leaves one here that began to work while the others went', async () => {
    file('a', 'b')
    const b = chat('b')
    const { calls, show } = engine([chat('open'), chat('a'), b])
    show()
    await click(header())
    const dialog = await everywhere()
    // Seen with the redraw that follows the first one's call.
    b.status = 'working'
    await click(button('Archive 2 chats', dialog))
    await settle()
    expect(calls).toEqual(['archive a'])
    expect(filed()).toEqual(['b'])
  })

  it('leaves alone what the person takes out while the others go', async () => {
    file('a', 'b')
    const { calls, gate, show } = engine([chat('open'), chat('a'), chat('b')])
    show()
    await click(header())
    gate.closed = true
    await click(button('Archive 2 chats', await everywhere()))
    await click(await menuEntry('b', 'Unarchive'))
    gate.closed = false
    gate.open.shift()?.()
    await settle()
    expect(calls).toEqual(['archive a'])
    expect(filed()).toEqual([])
  })

  it('takes the one out whose own call is on its way', async () => {
    file('a')
    const { gate, show, there } = engine([chat('open'), chat('a')])
    show()
    await click(header())
    gate.closed = true
    await click(button('Archive 1 chat', await everywhere()))
    // The store shows it archived at the click, and answers once for both.
    there.set('a', 1)
    show()
    await click(await menuEntry('a', 'Unarchive'))
    there.delete('a')
    gate.answer = false
    for (const go of gate.open) go()
    await settle()
    expect(filed()).toEqual([])
    expect(host.querySelector('[role="alert"]')).toBeNull()
  })

  it('stops when the list is closed, and leaves the rest here', async () => {
    file('a', 'b')
    const { calls, gate, show } = engine([chat('open'), chat('a'), chat('b')])
    show()
    await click(header())
    gate.closed = true
    await click(button('Archive 2 chats', await everywhere()))
    act(() => root.unmount())
    root = createRoot(host)
    show()
    gate.open.shift()?.()
    await settle()
    expect(calls).toEqual(['archive a'])
    expect(filed()).toEqual(['b'])
  })

  it('does not file one again that is taken out during the undo', async () => {
    file('a', 'b')
    const { gate, show } = engine([chat('open'), chat('a'), chat('b')])
    show()
    await click(header())
    await click(button('Archive 2 chats', await everywhere()))
    await settle()
    gate.closed = true
    await click(button('Undo'))
    gate.open.shift()?.()
    await settle()
    await click(await menuEntry('a', 'Unarchive'))
    gate.closed = false
    gate.open.shift()?.()
    await settle()
    expect(filed()).toEqual(['b'])
  })

  it('files them again though the list is drawn anew during the undo', async () => {
    file('a', 'b')
    const { gate, show, there } = engine([chat('open'), chat('a'), chat('b')])
    show()
    await click(header())
    await click(button('Archive 2 chats', await everywhere()))
    await settle()
    gate.closed = true
    await click(button('Undo'))
    act(() => root.unmount())
    root = createRoot(host)
    show()
    gate.closed = false
    gate.open.shift()?.()
    await settle()
    expect([...there.keys()]).toEqual([])
    expect(filed()).toEqual(['a', 'b'])
  })

  it('leaves an entry that an undo in another tab files again', async () => {
    const { show } = engine([chat('open'), chat('a')], ['a'])
    show()
    // The engine has not let go of it yet.
    await act(async () => {
      file('a')
      const newValue = localStorage.getItem(CHAT_LIST_ARRANGEMENT_KEY)
      const key = CHAT_LIST_ARRANGEMENT_KEY
      window.dispatchEvent(new StorageEvent('storage', { key, newValue }))
    })
    expect(filed()).toEqual(['a'])
  })

  it('leaves here what the engine refuses, and says how many', async () => {
    file('a', 'b')
    const { refuses, show } = engine([chat('open'), chat('a'), chat('b')])
    refuses.add('archive a')
    show()
    await click(header())
    await click(button('Archive 2 chats', await everywhere()))
    await settle()
    expect(filed()).toEqual(['a'])
    expect(host.querySelector('[role="alert"]')?.textContent).toBe(
      '1 chat could not be archived everywhere, and is still archived in this browser: offline',
    )
  })

  it('says how many an undo could not bring back, and keeps them archived', async () => {
    file('a', 'b')
    const { refuses, show, there } = engine([
      chat('open'),
      chat('a'),
      chat('b'),
    ])
    refuses.add('unarchive b')
    show()
    await click(header())
    await click(button('Archive 2 chats', await everywhere()))
    await settle()
    await click(button('Undo'))
    await settle()
    expect([...there.keys()]).toEqual(['b'])
    expect(filed()).toEqual(['a'])
    expect(host.querySelector('[role="alert"]')?.textContent).toBe(
      '1 chat could not be brought back, and is still archived everywhere.',
    )
  })

  it('can be put away, and stays away', async () => {
    file('a')
    const { calls, show } = engine([chat('open'), chat('a')])
    show()
    await click(header())
    button('Not now')?.focus()
    await click(button('Not now'))
    expect(line()).toBeUndefined()
    expect(document.activeElement).toBe(header())
    act(() => root.unmount())
    root = createRoot(host)
    show()
    if (!row('a')) await click(header())
    expect(row('a')).not.toBeNull()
    expect(line()).toBeUndefined()
    expect([calls, filed()]).toEqual([[], ['a']])
  })
})
