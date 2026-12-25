// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { PINNED_CONVERSATIONS_KEY } from '@/lib/pinned-conversations'
import { workingTracker } from '@/lib/working-chats'
import type { Conversation } from '@/types/chat'
import { ConversationSidebar } from './ConversationSidebar'

const NOW = 1_000_000_000
const chat = (id: string, extra: Partial<Conversation> = {}): Conversation => ({
  id,
  title: id,
  model: null,
  messages: [],
  createdAt: 1,
  updatedAt: NOW,
  ...extra,
})
const works = (id: string, extra: Partial<Conversation> = {}) =>
  chat(id, { status: 'working', ...extra })

let root: Root
let host: HTMLElement

const render = (
  conversations: Conversation[],
  activeId: string | null = null,
  needsKnown = true,
) =>
  act(() =>
    root.render(
      <TooltipProvider>
        <ConversationSidebar
          conversations={conversations}
          activeId={activeId}
          needsKnown={needsKnown}
          onSelect={vi.fn()}
          onRename={vi.fn()}
          onRemove={vi.fn()}
        />
      </TooltipProvider>,
    ),
  )
const setView = (view: object) =>
  localStorage.setItem('iii-chat-list-view', JSON.stringify(view))
const ids = () =>
  [...host.querySelectorAll('[data-conversation-id]')].map((r) =>
    r.getAttribute('data-conversation-id'),
  )
const headers = () =>
  [...host.querySelectorAll('.conversation-group-header')].map(
    (h) => h.textContent,
  )
const open = () =>
  act(() => host.querySelector<HTMLElement>('[data-shelf="working"]')?.click())
const pass = (ms: number) => act(() => void vi.advanceTimersByTime(ms))

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  vi.setSystemTime(NOW)
  setChatCapabilitiesForTests({ needsYou: true })
  setView({ workingSection: true })
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => {
    root.unmount()
    workingTracker.observe(null)
  })
  setChatCapabilitiesForTests(null)
  host.remove()
  localStorage.clear()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('the Working section', () => {
  it('takes the chats at work below the others, folded, with their number', () => {
    render([
      works('a'),
      chat('b'),
      works('c'),
      chat('z', { snoozed: { at: 1 } }),
    ])
    expect(ids()).toEqual(['b'])
    expect(headers()).toEqual(['Today1', 'Working2', 'Snoozed1'])
    render([chat('b')])
    pass(2_000)
    expect(headers()).toEqual(['Today1'])
  })

  it('gives a chat back two seconds after its turn, and not in between two', () => {
    render([works('a'), chat('b')])
    render([chat('a', { status: 'done' }), chat('b')])
    pass(1_999)
    expect(ids()).toEqual(['b'])
    render([works('a'), chat('b')])
    pass(5_000)
    expect(ids()).toEqual(['b'])
    render([chat('a', { status: 'done', updatedAt: NOW + 9_000 }), chat('b')])
    pass(2_000)
    expect(ids()).toEqual(['a', 'b'])
  })

  it('takes none before it is known who waits, so it hides no approval', () => {
    render([works('holds'), works('a')], null, false)
    expect(ids()).toEqual(['holds', 'a'])
    expect(headers()).toEqual(['Today2'])
    render([works('holds', { needsYou: 'approval' }), works('a')])
    expect(ids()).toEqual(['holds'])
  })

  it('gives it back at once when it needs the person or failed', () => {
    render([works('a'), works('b')])
    render([
      works('a', { needsYou: 'approval' }),
      chat('b', { status: 'error' }),
    ])
    expect(ids()).toEqual(['a', 'b'])
    expect(headers()).toEqual(['Today2'])
  })

  it('counts a sub-agent at work, and no chat that waits for an observer', () => {
    render([
      chat('main', { status: 'done' }),
      works('sub', { parentId: 'main' }),
      chat('watches', {
        status: 'done',
        waitingOn: { observers: 1, labels: ['the build'] },
      }),
    ])
    expect(ids()).toEqual(['watches'])
    expect(headers()).toEqual(['Today1', 'Working1'])
  })

  it('keeps the open chat in sight, on top the one written to last', () => {
    const typed = (createdAt: number) => ({
      messages: [{ id: 'm', role: 'user' as const, content: 'go', createdAt }],
    })
    const chats = [
      works('a', typed(5)),
      works('b', typed(9)),
      works('c', typed(7)),
    ]
    render(chats, 'a')
    expect(ids()).toEqual(['a'])
    open()
    expect(ids()).toEqual(['b', 'c', 'a'])
    // The agent writes on: nothing moves.
    render([{ ...chats[0], updatedAt: NOW + 5 }, ...chats.slice(1)], 'a')
    expect(ids()).toEqual(['b', 'c', 'a'])
  })

  it('leaves pinned and snoozed chats where they are', () => {
    localStorage.setItem(PINNED_CONVERSATIONS_KEY, '["pinned"]')
    render([works('pinned'), works('sleeps', { snoozed: { at: 1 } })])
    expect(ids()).toEqual(['pinned'])
    expect(headers()).toEqual(['Pinned1', 'Snoozed1'])
  })

  it.each(['none', 'project', 'harness'])(
    'stands below every group when grouped by %s',
    (grouping) => {
      localStorage.setItem('iii-chat-grouping-chosen', '1')
      setChatCapabilitiesForTests({ needsYou: true, harnesses: true })
      setView({ grouping, workingSection: true })
      render([
        works('a', { workingDir: '/w/x' }),
        chat('b', { workingDir: '/w/x' }),
      ])
      expect(ids()).toEqual(['b'])
      expect(headers().at(-1)).toBe('Working1')
    },
  )
})

describe('its switch', () => {
  const menu = () =>
    act(() =>
      host
        .querySelector<HTMLElement>('[aria-label="Chat view options"]')
        ?.click(),
    )
  const choice = () =>
    [
      ...document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]'),
    ].find((item) => item.textContent?.startsWith('Working section'))

  it('is off at first, and is remembered', () => {
    localStorage.clear()
    render([works('a'), chat('b')])
    expect(ids()).toEqual(['a', 'b'])
    menu()
    expect(choice()?.getAttribute('aria-checked')).toBe('false')
    act(() => choice()?.click())
    expect(ids()).toEqual(['b'])
    expect(localStorage.getItem('iii-chat-list-view')).toContain(
      '"workingSection":true',
    )
  })

  it('is not there where nobody says which chats wait for the person', () => {
    setChatCapabilitiesForTests({ needsYou: false })
    render([works('a'), chat('b')])
    expect(ids()).toEqual(['a', 'b'])
    menu()
    expect(choice()).toBeUndefined()
  })
})
