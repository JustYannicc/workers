// @vitest-environment jsdom
import { act, Profiler } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import type { ChatWindows } from '@/lib/chat-windows'
import { ringForCompletionEvent } from '@/lib/completion-bell'
import type { Notice } from '@/lib/notices/harness'
import { noticeDeviceId, updateNoticeSettings } from '@/lib/notices/settings'
import { NoticesHost } from './NoticesHost'
import { DONE_TOAST_MS } from './NoticeToasts'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const mocks = vi.hoisted(() => ({
  call: vi.fn(),
  /** The notices' first, then the harness's start. */
  handlers: [] as ((event: unknown) => void)[],
  observed: [] as string[],
  openConversation: vi.fn(),
  getSession: vi.fn(),
  once: vi.fn(async (_key: string, _act: () => Promise<boolean>) => true),
}))
vi.mock('@/lib/backend', () => ({ getDefaultBackend: () => ({ id: 'real' }) }))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: mocks.call,
    on: (_id: string, handler: (event: unknown) => void) => {
      mocks.handlers.push(handler)
      return () => {
        mocks.handlers = mocks.handlers.filter((other) => other !== handler)
      }
    },
    observe: (source: string) => {
      mocks.observed.push(source)
      return () => {}
    },
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  }),
}))
vi.mock('@/lib/conversations-context', () => ({
  useConversationsCtx: () => ({
    conversations: [{ id: 'chat-a', title: 'Groceries' }],
    conversationRecords: [{ id: 'chat-a', title: 'Groceries' }],
    openConversation: mocks.openConversation,
  }),
}))
vi.mock('@/lib/sessions/api', () => ({ getSession: mocks.getSession }))
vi.mock('@/lib/once-per-browser', () => ({ oncePerBrowser: mocks.once }))

const place = vi.fn(() => 'here')
const windows = {
  own: null as string | null,
  place,
  open: vi.fn(),
}
const uncover = vi.fn()
let commits = 0
let root: Root
let host: HTMLElement

async function mount({ covered = false } = {}) {
  await act(async () => {
    root.render(
      <Profiler
        id="notices"
        onRender={() => {
          commits += 1
        }}
      >
        <NoticesHost
          windows={windows as unknown as ChatWindows}
          covered={covered}
          uncover={uncover}
        />
      </Profiler>,
    )
  })
  await pass(300)
}

const pass = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })

let revision = 0
const notice = (patch: Partial<Notice> = {}): Notice => {
  revision += 1_000
  return {
    id: 'n-a',
    session_id: 'chat-a',
    kind: 'needs-you',
    revision,
    ...patch,
  }
}
const send = (op: 'show' | 'take-back', sent: Notice) =>
  mocks.handlers[0]({ op, notice: sent, ring: noticeDeviceId() })
const show = (sent: Notice) =>
  act(async () => {
    send('show', sent)
    await vi.advanceTimersByTimeAsync(50)
  })
const shownCalls = () =>
  mocks.call.mock.calls.filter(([id]) => id === 'harness::notices::shown')
const region = () =>
  document.querySelector('[role="region"][aria-label="Notifications"]')
const button = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (candidate) =>
      candidate.textContent === label ||
      candidate.getAttribute('aria-label') === label,
  )
const click = (label: string) =>
  act(async () => {
    button(label)?.click()
    await vi.advanceTimersByTimeAsync(50)
  })

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'Date', 'setInterval'],
  })
  localStorage.clear()
  sessionStorage.clear()
  vi.clearAllMocks()
  mocks.observed = []
  mocks.handlers = []
  mocks.call.mockResolvedValue({ ok: true, open: [] })
  mocks.once.mockResolvedValue(true)
  place.mockReturnValue('here')
  windows.own = null
  commits = 0
  vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  setChatCapabilitiesForTests({ notices: true })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  setChatCapabilitiesForTests(null)
  updateNoticeSettings({ mode: 'sound', onlyNeedsYou: false, showNames: false })
  vi.useRealTimers()
  vi.restoreAllMocks()
})

const bell = () =>
  ringForCompletionEvent(
    {
      session_id: 'chat-a',
      status: 'done',
      previous_status: 'working',
      timestamp: 1,
    } as never,
    { hierarchyResolved: true, status: 'working' },
  )

describe('NoticesHost', () => {
  it('an engine without notices: nothing is asked, drawn or heard, the bell rings', async () => {
    setChatCapabilitiesForTests({ notices: false })
    await mount()
    await pass(120_000)
    expect(mocks.call).not.toHaveBeenCalled()
    expect(mocks.observed).toEqual([])
    expect(region()).toBeNull()
    expect(await bell()).toBe(true)
  })

  it('N28: with notices the harness says who rings, until they are gone', async () => {
    await mount()
    expect(mocks.observed).toEqual([
      'harness::notices::on-changed',
      'harness::on-ready',
    ])
    expect(await bell()).toBe(false)
    await act(async () => setChatCapabilitiesForTests({ notices: false }))
    expect(await bell()).toBe(true)
  })

  it('N28: a harness that does not answer leaves the bell alone', async () => {
    mocks.call.mockRejectedValue({ code: 'function_not_found' })
    await mount()
    expect(await bell()).toBe(true)
  })

  it('N21: the toast says what happened and not where, and confirms itself', async () => {
    await mount()
    const asked = notice()
    await show(asked)
    expect(region()?.textContent).toContain('A chat needs you')
    expect(region()?.textContent).not.toContain('Groceries')
    expect(shownCalls()).toEqual([
      [
        'harness::notices::shown',
        { device_id: noticeDeviceId(), id: 'n-a', revision: asked.revision },
        expect.anything(),
      ],
    ])
  })

  it('N22: with names on it says which chat, from its own list', async () => {
    updateNoticeSettings({ showNames: true })
    await mount()
    await show(notice())
    expect(region()?.textContent).toContain('Groceries')
  })

  it('N17: taken back before it was drawn: never on screen, never confirmed', async () => {
    await mount()
    await act(async () => {
      const asked = notice()
      send('show', asked)
      send('take-back', asked)
      await vi.advanceTimersByTimeAsync(50)
    })
    expect(region()?.textContent ?? '').not.toContain('A chat needs you')
    expect(shownCalls()).toEqual([])
  })

  it('N16: the next one of a chat takes its place, and is confirmed too', async () => {
    await mount()
    await show(notice())
    await show(notice({ kind: 'failed' }))
    expect(region()?.textContent).toContain('A chat failed')
    expect(region()?.textContent).not.toContain('A chat needs you')
    expect(shownCalls()).toHaveLength(2)
  })

  it('N36: "done" goes by itself, what needs the person stays', async () => {
    await mount()
    await show(notice())
    await show(notice({ id: 'n-b', session_id: 'chat-b', kind: 'done' }))
    expect(region()?.textContent).toContain('A chat is done')
    mocks.call.mockResolvedValue({
      open: [{ ...notice(), revision: revision - 2_000 }],
    })
    await pass(DONE_TOAST_MS + 1_000)
    expect(region()?.textContent).not.toContain('A chat is done')
    expect(region()?.textContent).toContain('A chat needs you')
  })

  it('N15: four chats are one line, with nothing to open', async () => {
    await mount()
    await show(notice({ kind: 'done', chats: ['a', 'b', 'c', 'd'] }))
    expect(region()?.textContent).toContain('4 chats are done')
    expect(button('Open chat')).toBeUndefined()
  })

  it('N18: "ok: false" is no answer: the bell stays until there is one', async () => {
    mocks.call.mockResolvedValue({ ok: false, open: [notice()] })
    await mount()
    expect(await bell()).toBe(true)
    expect(region()?.textContent ?? '').not.toContain('A chat needs you')
    mocks.call.mockResolvedValue({ ok: true, open: [] })
    await pass(3_000)
    expect(await bell()).toBe(false)
  })

  it('a beat every half minute draws nothing', async () => {
    await mount()
    const before = commits
    const asked = mocks.call.mock.calls.length
    for (let i = 0; i < 10; i += 1) {
      window.dispatchEvent(new Event('pointerdown'))
      await pass(30_000)
    }
    expect(mocks.call.mock.calls.length).toBeGreaterThan(asked + 5)
    expect(commits).toBe(before)
  })
})

describe('N24: a click', () => {
  it('opens the chat and closes the toast', async () => {
    await mount()
    await show(notice())
    await click('Open chat')
    expect(mocks.openConversation).toHaveBeenCalledWith('chat-a')
    await pass(1_000)
    expect(region()?.textContent ?? '').not.toContain('A chat needs you')
  })

  it('brings the window of a chat that is in its own', async () => {
    place.mockReturnValue('away')
    await mount()
    await show(notice())
    await click('Open chat')
    expect(windows.open).toHaveBeenCalledWith('chat-a')
    expect(mocks.openConversation).not.toHaveBeenCalled()
  })

  it('with the settings open, closes them first', async () => {
    await mount({ covered: true })
    await show(notice())
    await click('Open chat')
    expect(uncover).toHaveBeenCalled()
    expect(mocks.openConversation).toHaveBeenCalledWith('chat-a')
  })

  it('on a chat that is gone says so', async () => {
    mocks.getSession.mockResolvedValue(null)
    await mount()
    await show(notice({ session_id: 'chat-z' }))
    await click('Open chat')
    expect(mocks.openConversation).not.toHaveBeenCalled()
    expect(region()?.textContent).toContain('This chat is gone')
  })

  it('on a chat this list has not loaded opens it', async () => {
    mocks.getSession.mockResolvedValue({ session_id: 'chat-z' })
    await mount()
    await show(notice({ session_id: 'chat-z' }))
    await click('Open chat')
    expect(mocks.openConversation).toHaveBeenCalledWith('chat-z')
  })

  it('on the cross closes it, and tells nobody to open anything', async () => {
    await mount()
    await show(notice())
    await click('Dismiss notification')
    await pass(1_000)
    expect(region()?.textContent ?? '').not.toContain('A chat needs you')
    expect(mocks.openConversation).not.toHaveBeenCalled()
  })
})
