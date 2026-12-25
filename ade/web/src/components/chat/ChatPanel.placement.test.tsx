// @vitest-environment jsdom
import { act, type ComponentProps, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  resetLimitWaitsForTests,
  seedLimitWaitsForTests,
} from '@/hooks/use-limit-waits'
import type { Conversation } from '@/types/chat'
import type { PageCommand } from '@/types/injectable-ui'
import type { ConversationSidebar } from '../sidebar/ConversationSidebar'

const mocks = vi.hoisted(() => ({
  narrow: false,
  ctx: {} as Record<string, unknown>,
  list: undefined as unknown,
}))
vi.mock('@/hooks/use-container-narrow', () => ({
  useContainerNarrow: () => [() => {}, mocks.narrow],
}))
vi.mock('@/lib/conversations-context', () => ({
  useConversationsCtx: () => mocks.ctx,
}))
vi.mock('@/components/sidebar/ConversationSidebar', () => ({
  ConversationSidebar: (props: unknown) => {
    mocks.list = props
    return null
  },
}))
vi.mock('./ChatView', () => ({
  ChatView: ({
    conversation,
    statusLine,
  }: {
    conversation: Conversation
    statusLine?: ReactNode
  }) => <main data-open={conversation.id}>{statusLine}</main>,
}))

import { TooltipProvider } from '@/components/shadcn/tooltip'
import { ChatPanel } from './ChatPanel'

const red = { id: 'g', name: 'Red', position: 0, revision: 1 }
const chat = (id: string, extra: Partial<Conversation> = {}): Conversation => ({
  id,
  title: id,
  model: null,
  messages: [],
  hydrated: true,
  createdAt: 1,
  updatedAt: 1,
  ...extra,
})
const list = () => mocks.list as ComponentProps<typeof ConversationSidebar>
const set = vi.fn(async () => ({}))
const calls = {
  select: vi.fn(),
  createNew: vi.fn(() => 'new'),
  setWorkingDir: vi.fn(),
  setDraftGroup: vi.fn(),
}

let offered: readonly PageCommand[]
/** The palette, with every set of commands that is registered now. */
const palette = {
  register: (commands: readonly PageCommand[]) => {
    offered = [...offered, ...commands]
    return () => {
      offered = offered.filter((command) => !commands.includes(command))
    }
  },
}
const snoozeCommand = () => {
  const command = offered.find((c) => c.title === 'Snooze chat: In 1 hour')
  return command?.enabled?.() ? command : undefined
}

let root: Root
let host: HTMLElement
const render = (
  conversations: Conversation[],
  activeId: string,
  more: object = {},
) => {
  mocks.ctx = {
    conversations,
    archivedConversations: { chats: [], below: [] },
    activeId,
    active: conversations.find((c) => c.id === activeId) ?? null,
    watchConversation: () => () => {},
    backend: {},
    modelOptions: [],
    connectionState: 'connected',
    missingConversationIds: new Set<string>(),
    snoozing: { available: true, set },
    draftGroups: { of: new Map(), set: calls.setDraftGroup },
    ...calls,
    ...more,
  }
  return act(async () =>
    root.render(
      <TooltipProvider>
        <ChatPanel density="dock" commands={palette} />
      </TooltipProvider>,
    ),
  )
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  offered = []
  mocks.narrow = false
  mocks.list = undefined
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  resetLimitWaitsForTests()
  vi.unstubAllGlobals()
})

it('says in the open chat that it sleeps, and wakes it from there', async () => {
  await render([chat('a', { snoozed: { at: 1 } }), chat('b')], 'a')
  expect(host.querySelector('main')?.textContent).toBe('Snoozed·Wake now')
  await act(async () => host.querySelector<HTMLElement>('main button')?.click())
  expect(set).toHaveBeenCalledExactlyOnceWith('a', null)
  // Awake as soon as it asks for something, whatever the engine says yet.
  const listNeedsYou = async () => new Map([['a', 'approval']])
  await render([chat('a', { snoozed: { at: 1 } }), chat('b')], 'a', {
    backend: { listNeedsYou },
  })
  expect(host.querySelector('main')?.textContent).toBe('')
})

it('opens the next chat once the open one sleeps, else a new one', async () => {
  await render([chat('a'), chat('b', { updatedAt: 9 }), chat('c')], 'a')
  await act(async () => list().snooze?.snooze(['a'], {}, { order: ['a', 'c'] }))
  expect(calls.select).toHaveBeenCalledExactlyOnceWith('c')
  await act(async () => list().snooze?.snooze(['a'], {}, { order: ['a'] }))
  expect(calls.createNew).toHaveBeenCalledOnce()
  expect(calls.select).toHaveBeenCalledOnce()
})

it('starts a chat for a group in its folder, and says which one', async () => {
  await render([chat('a', { chatGroup: red })], 'a')
  await act(async () => list().onCreateInGroup?.(red, '/work/x'))
  expect(calls.setDraftGroup).toHaveBeenCalledExactlyOnceWith('new', red)
  expect(calls.setWorkingDir).toHaveBeenCalledExactlyOnceWith('new', '/work/x')
  const renamed = { ...red, name: 'Ruby', revision: 2 }
  await render(
    [chat('new', { draft: true }), chat('a', { chatGroup: renamed })],
    'new',
    { draftGroups: { of: new Map([['new', red]]), set: vi.fn() } },
  )
  expect(host.querySelector('main')?.textContent).toBe('In group Ruby')
})

it('goes on from the palette to a main chat, never to one below another', async () => {
  // Fresh ones: side chats that rest for hours are cleared away.
  const now = Date.now()
  const below = (id: string, updatedAt: number, sessionMetadata: object) =>
    chat(id, {
      updatedAt,
      sessionMetadata: sessionMetadata as Record<string, unknown>,
    })
  await render(
    [
      chat('a', { updatedAt: now + 10 }),
      chat('sub', { parentId: 'a', updatedAt: now + 9 }),
      below('kept', now + 8, { side_chat_of: 'c', side_chat_keep: true }),
      chat('c', { updatedAt: now + 1 }),
    ],
    'a',
  )
  await act(async () => snoozeCommand()?.run())
  expect(set).toHaveBeenCalledExactlyOnceWith('a', {
    until: expect.any(Number),
  })
  expect(calls.select).toHaveBeenCalledExactlyOnceWith('c')
  // A side chat that was kept goes with its main chat: the engine refuses it.
  await render(
    [
      below('kept', now + 8, { side_chat_of: 'c', side_chat_keep: true }),
      chat('c'),
    ],
    'kept',
  )
  expect(snoozeCommand()).toBeUndefined()
})

it('knows what waits on the person with the list out of sight too', async () => {
  mocks.narrow = true
  const listNeedsYou = vi.fn(async () => new Map([['a', 'approval']]))
  await render([chat('a')], 'a', { backend: { listNeedsYou } })
  expect(mocks.list).toBeUndefined()
  expect(listNeedsYou).toHaveBeenCalledOnce()
  expect(snoozeCommand()).toBeUndefined()
})

it('tells the list which chats go on after their limit, none that is archived', async () => {
  const wait = (sessionId: string) => ({
    sessionId,
    turnId: 't',
    state: 'waiting' as const,
    resetsAtMs: 9,
    dueAtMs: 9,
    ownTry: false,
    trying: false,
    lastTriedAtMs: null,
    canCarryOn: true,
  })
  await render([chat('a'), chat('b')], 'a', {
    archivedConversations: { chats: [chat('filed')], below: [] },
  })
  await act(async () => seedLimitWaitsForTests([wait('b'), wait('filed')]))
  const carriesOn = (chats: readonly Conversation[] = []) =>
    chats.map((c) => c.carriesOn?.untilMs)
  expect(carriesOn(list().conversations)).toEqual([undefined, 9])
  expect(carriesOn(list().archive?.chats)).toEqual([undefined])
})

it('tells the list once it is known what waits on the person', async () => {
  let answer = (_: Map<string, string>) => {}
  const listNeedsYou = () =>
    new Promise<Map<string, string>>((resolve) => {
      answer = resolve
    })
  await render([chat('a')], 'a', { backend: { listNeedsYou } })
  expect(list().needsKnown).toBe(false)
  await act(async () => answer(new Map()))
  expect(list().needsKnown).toBe(true)
})
