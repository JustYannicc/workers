// @vitest-environment jsdom
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { setMentionSessionOpener } from '@/lib/mentions/open-session'
import { iiiMentionRuntime, setMentionRuntime } from '@/lib/mentions/runtime'
import type { Conversation, Message } from '@/types/chat'
import { ForkReplyButton } from './ForkReplyButton'
import { ForkLinesUnder } from './ForkRows'
import { copiesOf, ForkContext, originalOf } from './fork-links'
import { useForkChat } from './use-fork-chat'

const call = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getIiiClient: async () => ({ call }),
}))

let container: HTMLDivElement
let root: Root
const opened = vi.fn()
const failed = vi.fn()
const drafted = vi.fn()
let forgetOpener: () => void

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  setMentionRuntime({
    listProviders: async () => [
      {
        v: 1,
        name: 'session',
        label: 'Sessions',
        icon: 'session',
        search: 'session::mention::search',
        getFunctionId: 'session::mention::get',
      },
    ],
    search: async () => [],
    get: async (_provider, id) =>
      id === 'gone'
        ? null
        : { id, label: `Title of ${id}`, open: { session: id } },
  })
  forgetOpener = setMentionSessionOpener(opened)
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})

afterEach(async () => {
  await act(async () => root.unmount())
  container.remove()
  forgetOpener()
  setMentionRuntime(iiiMentionRuntime)
  for (const mock of [call, opened, failed, drafted]) mock.mockReset()
  vi.unstubAllGlobals()
})

async function settle() {
  for (let i = 0; i < 4; i++) {
    await act(async () => {
      await new Promise<void>((resolve) => setTimeout(resolve, 0))
    })
  }
}
async function render(node: ReactNode) {
  await act(async () => root.render(node))
  await settle()
}

const said = (id: string, role: 'user' | 'assistant', createdAt: number) =>
  ({ id, role, content: id, createdAt }) as Message
const chat = (over: Partial<Conversation> = {}) =>
  ({
    id: 'main',
    title: 'Webhook retries',
    createdAt: 0,
    messages: [
      said('e1', 'user', 1),
      said('e2:0', 'assistant', 2),
      said('e3', 'user', 3),
      said('e4', 'assistant', 4),
    ],
    ...over,
  }) as Conversation
const copy = (id: string, at: number, entry?: string) =>
  chat({
    id,
    createdAt: at,
    forkedFrom: 'main',
    ...(entry
      ? { forkPoint: { source_entry_id: entry, entry_id: `${id}-${entry}` } }
      : {}),
  })

function Chat({
  conversation = chat(),
  known,
  canFork = true,
  words,
}: {
  conversation?: Conversation
  known?: Conversation[]
  canFork?: boolean
  words?: string
}) {
  const { links, forkFromHere } = useForkChat({
    conversation,
    known,
    canFork,
    onDraft: drafted,
    onFailed: failed,
  })
  return (
    <ForkContext.Provider value={links}>
      {conversation.messages.map((m) => (
        <div key={m.id} data-row={m.id}>
          <ForkLinesUnder messageId={m.id} />
        </div>
      ))}
      <ForkReplyButton entryId="e2" />
      <button
        type="button"
        data-command=""
        onClick={() => void forkFromHere(words ?? '')}
      />
    </ForkContext.Provider>
  )
}
const button = () =>
  container.querySelector<HTMLButtonElement>('[data-message-action="fork"]')
const row = (id: string) =>
  container.querySelector(`[data-row="${id}"]`)?.textContent
async function click(selector: string) {
  const target = container.querySelector<HTMLElement>(selector)
  await act(async () => target?.click())
  await settle()
}

describe('the Fork button', () => {
  it('forks at its reply, opens the copy and sends nothing', async () => {
    call.mockResolvedValue({ session_id: 'copy' })
    await render(<Chat />)
    await click('[data-message-action="fork"]')
    expect(call.mock.calls).toEqual([
      [
        'harness::fork',
        {
          session_id: 'main',
          entry_id: 'e2',
          idempotency_key: expect.any(String),
        },
      ],
    ])
    expect(opened).toHaveBeenCalledWith('copy')
  })

  it('makes one copy of two clicks', async () => {
    let answer = (_: unknown) => {}
    call.mockReturnValue(new Promise((resolve) => (answer = resolve)))
    await render(<Chat />)
    await click('[data-message-action="fork"]')
    expect(button()?.disabled).toBe(true)
    await click('[data-message-action="fork"]')
    expect(call).toHaveBeenCalledTimes(1)
    await act(async () => answer({ session_id: 'copy' }))
    await settle()
    expect(button()?.disabled).toBe(false)
  })

  it('asks again with the same key when the answer got lost', async () => {
    call
      .mockRejectedValueOnce(new Error('connection closed'))
      .mockResolvedValueOnce({ session_id: 'copy' })
    await render(<Chat />)
    await click('[data-message-action="fork"]')
    expect(call).toHaveBeenCalledTimes(2)
    expect(call.mock.calls[1]).toEqual(call.mock.calls[0])
    expect(opened).toHaveBeenCalledWith('copy')
    expect(failed).not.toHaveBeenCalled()
  })

  it("says why in the harness's words, and asks once", async () => {
    const message = 'Codex can’t be forked yet.'
    call.mockRejectedValue(
      new Error(JSON.stringify({ code: 'unsupported_by_harness', message })),
    )
    await render(<Chat />)
    await click('[data-message-action="fork"]')
    expect(call).toHaveBeenCalledTimes(1)
    expect(failed).toHaveBeenCalledWith(message)
    expect(opened).not.toHaveBeenCalled()
  })

  it('leaves the person where they went meanwhile', async () => {
    let answer = (_: unknown) => {}
    call.mockReturnValue(new Promise((resolve) => (answer = resolve)))
    await render(<Chat />)
    await click('[data-message-action="fork"]')
    await render(<Chat conversation={chat({ id: 'other' })} />)
    await act(async () => answer({ session_id: 'copy' }))
    await settle()
    expect(opened).not.toHaveBeenCalled()
  })

  it('is not there where a copy could not go on', async () => {
    await render(<Chat canFork={false} />)
    expect(button()).toBeNull()
  })
})

describe('/fork', () => {
  it('forks at the last reply and leaves the words unsent in the copy', async () => {
    call.mockImplementation(async (id: string) =>
      id === 'harness::fork' ? { session_id: 'copy' } : {},
    )
    await render(<Chat words="with Postgres" />)
    await click('[data-command]')
    expect(call.mock.calls[0][1]).not.toHaveProperty('entry_id')
    expect(call.mock.calls.map(([id]) => id)).toEqual([
      'harness::fork',
      'session::set-draft',
    ])
    expect(call.mock.calls[1][1]).toEqual({
      session_id: 'copy',
      draft: 'with Postgres',
    })
    expect(drafted).toHaveBeenCalledWith('copy', 'with Postgres')
  })
})

describe('the links', () => {
  it('shows a copy under the reply it was made at, and more than three as a number', async () => {
    const side = chat({
      id: 'side',
      createdAt: 9,
      forkedFrom: 'main',
      sessionMetadata: { side_chat_of: 'main' },
    })
    const known = [copy('b', 8, 'e4'), copy('a', 5, 'e2'), side]
    await render(<Chat known={known} />)
    expect(row('e2:0')).toContain('Open forkTitle of a')
    expect(row('e4')).toContain('Open forkTitle of b')
    expect(row('e1')).toBe('')
    expect(container.textContent).not.toContain('Title of side')

    const four = ['a', 'b', 'c', 'd'].map((id, at) => copy(id, 10 + at, 'e2'))
    await render(<Chat known={four} />)
    expect(row('e2:0')).toBe('4 forks from here')
    await click('[data-row="e2:0"] button')
    expect(row('e2:0')).toContain('Title of d')
  })

  it('says in the copy where it came from, under the last copied row', async () => {
    const messages = [
      said('c1', 'user', 1),
      said('c2', 'assistant', 2),
      said('n1', 'user', 12),
    ]
    const own = {
      ...copy('c', 10),
      messages,
      workingDir: '/w',
      forkPoint: { source_entry_id: 'e2', entry_id: 'c2' },
    }
    await render(
      <Chat conversation={own} known={[chat({ workingDir: '/w' })]} />,
    )
    expect(row('c2')).toBe(
      'Forked fromTitle of main· Both work in the same folder',
    )
    await render(
      <Chat conversation={{ ...own, forkedFrom: 'gone' }} known={[]} />,
    )
    expect(row('c2')).toBe('Forked from a deleted chat')
  })

  it('finds the row by time where the entry has none or is unknown', () => {
    const own = { ...copy('c', 3), messages: chat().messages }
    expect(originalOf(own, [])).toEqual({
      id: 'main',
      under: 'e2:0',
      sameFolder: false,
    })
    expect(copiesOf(chat(), [copy('a', 4, 'call-result')])).toEqual([
      ['e3', ['a']],
    ])
    expect(originalOf({ ...own, messages: [] }, [])?.under).toBeNull()
    expect(originalOf(chat(), [])).toBeNull()
  })
})
