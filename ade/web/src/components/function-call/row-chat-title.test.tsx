// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  chatMentionViews,
  publishLiveMentionViews,
} from '@/lib/mentions/live-views'
import { setMentionSessionOpener } from '@/lib/mentions/open-session'
import { iiiMentionRuntime, setMentionRuntime } from '@/lib/mentions/runtime'
import type { RegisteredRenderer } from '@/lib/ui-slots'
import type { FunctionCallMessage } from '@/types/chat'
import type { FunctionCallRowSummary } from '@/types/injectable-ui'
import { FunctionCallCard } from './FunctionCallCard'

const slots = vi.hoisted(() => ({ injected: [] as RegisteredRenderer[] }))
vi.mock('@/lib/ui-slots', async (original) => ({
  ...(await original<typeof import('@/lib/ui-slots')>()),
  useExtRenderers: () => slots.injected,
}))

let root: Root
let host: HTMLElement
let stop: () => void
const open = vi.fn()
/** What the engine still knows of a chat this tab does not hold. */
let stored: Record<string, string>
const get = vi.fn(async (_provider: unknown, id: string) =>
  id in stored ? { id, label: stored[id], open: { session: id } } : null,
)

const hold = (title: string) =>
  act(async () =>
    publishLiveMentionViews('session', chatMentionViews([{ id: 's1', title }])),
  )

async function show(
  summary: FunctionCallRowSummary,
  extra: Partial<FunctionCallMessage> = {},
) {
  slots.injected.length = 0
  slots.injected.push({
    scope: 'demo',
    path: 'demo/page.js',
    renderer: {
      id: 'demo/page.js#test',
      isMatch: () => true,
      tryRender: () => null,
      rowSummary: () => summary,
    },
  })
  const message: FunctionCallMessage = {
    id: 'm1',
    role: 'function-call',
    functionId: 'demo::read',
    createdAt: 0,
    input: { id: 'x' },
    output: { content: [], details: null },
    ...extra,
  }
  await act(async () => root.render(<FunctionCallCard message={message} />))
  await act(async () => {
    await new Promise<void>((resolve) => setTimeout(resolve, 0))
  })
}
const chat = (title: string, text: string): FunctionCallRowSummary => ({
  title,
  link: { text, to: { session: 's1' } },
})
const link = () => host.querySelector<HTMLElement>('.chat-tool-row__link')
const toggle = () =>
  host.querySelector<HTMLElement>('[data-message-action="toggle"]')
const title = () => host.querySelector('.chat-tool-row__title')?.textContent

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  stored = {}
  setMentionRuntime({
    listProviders: async () => [
      {
        v: 1,
        name: 'session',
        label: 'Sessions',
        search: 'session::mention::search',
        getFunctionId: 'session::mention::get',
      },
    ],
    search: async () => [],
    get,
  })
  stop = setMentionSessionOpener(open)
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  stop()
  publishLiveMentionViews('session', new Map())
  setMentionRuntime(iiiMentionRuntime)
  vi.unstubAllGlobals()
})

describe('a chat named on a row', () => {
  it('goes by its title as it is now, everywhere on the row', async () => {
    await hold('Fix login bug')
    await show(chat('Read a chat in full', 'a chat'))
    expect(title()).toBe('Read Fix login bug in full')
    expect(link()?.textContent).toBe('Fix login bug')
    expect(link()?.parentElement?.className).toBe('chat-tool-row__sentence')
    expect(toggle()?.contains(link())).toBe(false)
    // A name that is in the rest of the sentence too.
    await hold('in')
    expect(title()).toBe('Read in in full')
    expect(link()?.textContent).toBe('in')
    expect(toggle()?.title).toBe('Read in in full')
    expect(toggle()?.getAttribute('aria-label')).toBe('Read in in full')
    expect(host.innerHTML).not.toContain('a chat')
  })

  it('names the toggle by the line under the title too', async () => {
    await hold('Fix login bug')
    const description = 'Look at the other chat'
    await show(chat('Read a chat', 'a chat'), { description })
    expect(host.querySelector('.chat-tool-row__subtitle')?.textContent).toBe(
      description,
    )
    expect(toggle()?.getAttribute('aria-label')).toBe(
      'Read Fix login bug, Look at the other chat',
    )
    await show(chat('Read a chat', 'a chat'), {
      description,
      output: undefined,
      pendingApproval: true,
    })
    expect(toggle()?.getAttribute('aria-label')).toBe(
      'Read Fix login bug, Waiting for your approval · Look at the other chat',
    )
  })

  it('keeps a title with a line break on one line', async () => {
    await hold('Fix\nlogin')
    await show(chat('Read a chat in full', 'a chat'))
    expect(toggle()?.title).toBe('Read Fix login in full')
    expect(link()?.nextElementSibling?.textContent).toBe(' in full')
  })

  it('opens the chat and leaves the row closed', async () => {
    await hold('Fix login bug')
    await show(chat('Read a chat', 'a chat'))
    act(() => link()?.click())
    expect(open).toHaveBeenCalledExactlyOnceWith('s1')
    expect(toggle()?.getAttribute('aria-expanded')).toBe('false')
    act(() => toggle()?.click())
    expect(toggle()?.getAttribute('aria-expanded')).toBe('true')
  })

  it('is plain text, but live, where no chat can be opened', async () => {
    stop()
    await hold('Fix login bug')
    await show(chat('Read a chat', 'a chat'))
    expect(link()).toBeNull()
    expect(title()).toBe('Read Fix login bug')
    await hold('Fix the login loop')
    expect(title()).toBe('Read Fix the login loop')
    expect(
      host
        .querySelector('.chat-tool-row__title [title]')
        ?.getAttribute('title'),
    ).toBe('Read Fix the login loop')
  })

  it('is read when this tab does not hold the chat', async () => {
    stored.s1 = 'Fix login bug'
    await show(chat('Read a chat', 'a chat'))
    expect(title()).toBe('Read Fix login bug')
    expect(get).toHaveBeenCalledOnce()
  })

  it("keeps the worker's words for a deleted one, with nothing to open", async () => {
    await show(chat('Read Old plan', 'Old plan'))
    expect(host.querySelector('[data-chat-gone]')?.textContent).toBe(
      'Old plan (deleted)',
    )
    expect(host.querySelector('.chat-tool-row__sentence button')).toBeNull()
  })

  it('is not looked for here when the call ran on another machine', async () => {
    await hold('Fix login bug')
    await show(chat('Read a chat', 'a chat'), { calledNamespace: 'laptop' })
    expect(title()).toBe('Read a chat')
    expect(link()).toBeNull()
    expect(get).not.toHaveBeenCalled()
  })

  it('reads nothing for a row that names no chat', async () => {
    await show({ title: 'Read a.ts' })
    expect(title()).toBe('Read a.ts')
    expect(get).not.toHaveBeenCalled()
  })
})
