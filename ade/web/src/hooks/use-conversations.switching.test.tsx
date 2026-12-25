// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Composer } from '@/components/chat/Composer'
import { RichComposerFromProps } from '@/components/chat/composer/tiptap/like-classic/props.fixture'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { insertIntoComposer } from '@/lib/composer-insert'
import { getIiiClient } from '@/lib/iii-client'
import { fetchTranscriptTail, listSessions } from '@/lib/sessions/api'
import { type ConversationsApi, useConversations } from './use-conversations'

/**
 * Two chats that were written and never sent, and the person goes back and
 * forth between them without a pause: neither loses a word to the other, in
 * today's composer and in the rich one, and with both open side by side.
 */

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/sessions/api', async (original) => ({
  ...(await original<typeof import('@/lib/sessions/api')>()),
  listSessions: vi.fn(),
  getSession: vi.fn(),
  fetchTranscriptTail: vi.fn(),
  ensureSession: vi.fn(),
  patchSessionMeta: vi.fn(),
  setSessionDraft: vi.fn(),
  setSessionMeta: vi.fn(),
}))
vi.mock('@/lib/sessions/events', () => ({
  subscribeSessionDirectory: vi.fn(() => () => {}),
  subscribeSessionTranscript: () => () => {},
}))

const composers = { classic: Composer, rich: RichComposerFromProps }
type Kind = keyof typeof composers

let api: ConversationsApi
let root: Root | null = null

/** A chat's composer, keyed and filled as the chat panel does it. */
function Pane({ kind, id }: { kind: Kind; id: string }) {
  const Shown = composers[kind]
  return (
    <div data-chat={id}>
      <Shown
        composerId={id}
        sessionId={id}
        model="made-up::model"
        modelOptions={[]}
        permissionMode="manual"
        thinkingLevel="default"
        onModelChange={vi.fn()}
        onThinkingLevelChange={vi.fn()}
        onPermissionModeChange={vi.fn()}
        onSubmit={vi.fn()}
        initialText={api.getDraftText(id)}
        onTextChange={(text, places) => api.setDraftText(id, text, places)}
      />
    </div>
  )
}

/** `open`: the chats side by side; without it the active one alone. */
function Page({ kind, open }: { kind: Kind; open?: readonly string[] }) {
  api = useConversations(undefined, false, true)
  const shown = open ?? (api.activeId ? [api.activeId] : [])
  return (
    <TooltipProvider>
      {shown.map((id) => (
        <Pane key={id} kind={kind} id={id} />
      ))}
    </TooltipProvider>
  )
}

const show = (kind: Kind, open?: readonly string[]) =>
  act(async () => root?.render(<Page kind={kind} open={open} />))
/** A fresh mount of everything: what a browser restart does to it. */
async function boot(kind: Kind, open?: readonly string[]) {
  if (root) await act(async () => root?.unmount())
  document.body.innerHTML = ''
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await show(kind, open)
}
const words = (id: string) =>
  document
    .querySelector(`[data-chat="${id}"] [contenteditable="true"]`)
    ?.textContent?.trim()
const write = (id: string, text: string) =>
  insertIntoComposer(text, { inline: true, focus: false, composerId: id })
/** The words without the spaces an insert puts around them. */
const kept = (id: string) => api.getDraftText(id)?.replace(/\s+/g, ' ').trim()

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('matchMedia', (media: string) => ({
    matches: false,
    media,
    addEventListener: () => {},
    removeEventListener: () => {},
  }))
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  const nowhere = new DOMRect()
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [nowhere],
      getBoundingClientRect: () => nowhere,
    })
  }
  localStorage.clear()
  vi.mocked(getIiiClient).mockResolvedValue({
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  } as never)
  vi.mocked(listSessions).mockResolvedValue([])
  vi.mocked(fetchTranscriptTail).mockResolvedValue({
    items: [],
    hasMore: false,
  })
})

afterEach(async () => {
  if (root) await act(async () => root?.unmount())
  root = null
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

/** Two unsent chats, each with its first words and a model of its own. */
async function two(kind: Kind) {
  await boot(kind)
  const first = api.activeId as string
  await act(async () => write(first, 'pears'))
  await act(async () => api.setModel(first, 'made-up::one'))
  await act(async () => void api.createNew())
  const second = api.activeId as string
  expect(second).not.toBe(first)
  await act(async () => write(second, 'plums'))
  await act(async () => api.setModel(second, 'made-up::two'))
  return [first, second] as const
}
const modelOf = (id: string) =>
  api.conversations.find((chat) => chat.id === id)?.model

describe.each<Kind>(['classic', 'rich'])('%s', (kind) => {
  it('going back and forth without a pause keeps both drafts whole', async () => {
    const [first, second] = await two(kind)
    const said: Record<string, string[]> = {
      [first]: ['pears'],
      [second]: ['plums'],
    }
    for (let turn = 1; turn <= 6; turn++) {
      const id = turn % 2 === 1 ? first : second
      await act(async () => api.select(id))
      // The words and the way out in one go: nothing gets time to settle.
      await act(async () => {
        write(id, `${id === first ? 'a' : 'b'}${turn}`)
        api.select(id === first ? second : first)
      })
      said[id].push(`${id === first ? 'a' : 'b'}${turn}`)
    }
    for (const id of [first, second]) {
      expect(kept(id)).toBe(said[id].join(' '))
      await act(async () => api.select(id))
      expect(words(id)?.replace(/\s+/g, ' ')).toBe(said[id].join(' '))
    }
    expect([modelOf(first), modelOf(second)]).toEqual([
      'made-up::one',
      'made-up::two',
    ])
    // Both are still there, each with its own, after a restart.
    await boot(kind)
    for (const id of [first, second]) {
      expect(kept(id)).toBe(said[id].join(' '))
    }
    expect([modelOf(first), modelOf(second)]).toEqual([
      'made-up::one',
      'made-up::two',
    ])
  })

  it('two boxes side by side never take each other’s words', async () => {
    const both = await two(kind)
    await show(kind, both)
    const [first, second] = both
    await act(async () => {
      for (let turn = 1; turn <= 5; turn++) {
        write(first, `a${turn}`)
        write(second, `b${turn}`)
      }
    })
    expect(kept(first)).toBe('pears a1 a2 a3 a4 a5')
    expect(kept(second)).toBe('plums b1 b2 b3 b4 b5')
    expect(words(first)?.replace(/\s+/g, ' ')).toBe(kept(first))
    expect(words(second)?.replace(/\s+/g, ' ')).toBe(kept(second))
  })
})
