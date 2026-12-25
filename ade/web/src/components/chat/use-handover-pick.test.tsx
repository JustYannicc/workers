// @vitest-environment jsdom
import { act, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ChatBackend } from '@/lib/backend'
import type { HarnessPickResult } from '@/lib/backend/types'
import { parseHarnessCatalog } from '@/lib/harnesses'
import { getSession } from '@/lib/sessions/api'
import { readEarlierPart } from '@/lib/sessions/handover'
import type { StoredPick } from '@/lib/sessions/pending-handover'
import type { Conversation, Message } from '@/types/chat'
import { useHandoverPick } from './use-handover-pick'
import { useHarnessSwitch } from './use-harness-switch'

vi.mock('@/lib/sessions/api', () => ({ getSession: vi.fn() }))
vi.mock('@/lib/sessions/handover', () => ({ readEarlierPart: vi.fn() }))

const both = { switch_from: true, switch_to: true }
const catalog = parseHarnessCatalog({
  switch_when: ['next_message'],
  harnesses: [
    { id: 'codex', name: 'Codex', state: 'ready', capabilities: both },
    { id: 'claude', name: 'Claude Code', state: 'ready', capabilities: both },
    { id: 'opencode', name: 'OpenCode', state: 'ready', capabilities: both },
  ],
})
const [, claude, opencode] = catalog.harnesses
const message = (id: string): Message => ({
  id,
  role: 'assistant',
  content: 'Done.',
  createdAt: 1,
})
const chat: Conversation = {
  id: 's-1',
  title: 'Chat',
  model: 'codex::gpt',
  harness: 'codex',
  started: true,
  messages: [message('e1')],
  createdAt: 1,
  updatedAt: 1,
}
const refusal = (more: object): HarnessPickResult => ({
  status: 'refused',
  code: 'switch_refused',
  message: 'No.',
  ...more,
})

const onNotice = vi.fn()
const announce = vi.fn()
const onOpenPicker = vi.fn()
const onNewChat = vi.fn()
const onInterrupted = vi.fn()
const onNotStored = vi.fn()
const pickHarness = vi.fn()
let api: ReturnType<typeof useHandoverPick>
let edit: (change: Partial<Conversation>) => void
let setEnabled: (enabled: boolean) => void
let unmount = () => {}

/** Stores a pick as the harness does, and answers it. */
const stores = async (
  _id: string,
  harness: string,
  choice?: Record<string, unknown>,
): Promise<HarnessPickResult> => ({
  status: 'picked',
  pending: choice
    ? {
        harness,
        model: choice.model,
        thinking_level: choice.thinkingLevel,
        speed: choice.speed,
        model_options: choice.modelOptions,
      }
    : null,
  ...(choice ? { messages: 42 } : {}),
})

async function open(over: Partial<Conversation> = {}, first = true) {
  const root = createRoot(
    document.body.appendChild(document.createElement('div')),
  )
  function Probe() {
    const [conversation, set] = useState<Conversation>({ ...chat, ...over })
    const [enabled, enable] = useState(first)
    setEnabled = enable
    edit = (change) => set((before) => ({ ...before, ...change }))
    const questions = useHarnessSwitch({
      backend: {} as ChatBackend,
      sessionId: 's-1',
      harness: conversation.harness ?? 'iii',
      catalog,
      onSwitched: () => {},
      onNotice,
      onNewChat,
    })
    api = useHandoverPick({
      enabled,
      backend: { id: 'real', pickHarness } as unknown as ChatBackend,
      conversation,
      catalog,
      working: false,
      questions,
      onStored: (pick: StoredPick | null) =>
        edit({ sessionMetadata: pick ? { pending_handover: pick } : {} }),
      onHarness: (harness) => edit({ harness }),
      onNotice,
      announce,
      onOpenPicker,
      onInterrupted,
      onNotStored,
    })
    return <>{questions.dialog}</>
  }
  await act(async () => root.render(<Probe />))
  unmount = () => act(() => root.unmount())
}

const pending = (harness: string, more = {}) => ({
  sessionMetadata: { pending_handover: { harness, ...more } },
})
const OPUS = { model: 'claude::opus', effort: 'high' }
const pick = async (target = claude) => {
  await act(async () => api.pick(target, OPUS))
}
const press = (label: string) =>
  act(async () => {
    const found = [...document.querySelectorAll('button')].find(
      (button) => button.textContent === label,
    )
    if (!found) throw new Error(`Missing button: ${label}`)
    found.click()
  })

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.clearAllMocks()
  pickHarness.mockReset().mockImplementation(stores)
  vi.mocked(getSession).mockReset().mockResolvedValue(null)
  vi.mocked(readEarlierPart).mockReset().mockResolvedValue(null)
})
afterEach(() => {
  unmount()
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

describe('a pick', () => {
  it('is stored with all that was picked, and asks nothing', async () => {
    await open()
    await pick()
    expect(pickHarness).toHaveBeenCalledExactlyOnceWith('s-1', 'claude', {
      model: 'claude::opus',
      thinkingLevel: 'high',
      speed: 'standard',
    })
    expect(api.stored).toMatchObject({ harness: 'claude', model: OPUS.model })
    expect(api.messages).toBe(42)
    expect(onInterrupted).not.toHaveBeenCalled()
    expect(onNotStored).not.toHaveBeenCalled()
    expect(
      document.querySelector('[role="alertdialog"], [role="dialog"]'),
    ).toBeNull()
    expect(onNotice).not.toHaveBeenCalled()
  })

  it('shows at once and holds sends only while the call runs', async () => {
    let answer = (_result: HarnessPickResult) => {}
    pickHarness.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    await open()
    await pick()
    expect(api.shown?.harness).toBe('claude')
    // The line waits for the harness's yes.
    expect(api.stored).toBeNull()
    expect(api.busy).toBe(true)
    await act(async () => answer(refusal({ reason: 'turn_running' })))
    expect(api.shown).toBeNull()
    expect(api.busy).toBe(false)
    expect(onNotice).toHaveBeenCalledExactlyOnceWith('No.')
  })

  it('stores the last of several made meanwhile', async () => {
    let answer = () => {}
    pickHarness.mockImplementationOnce(
      (...args: Parameters<typeof stores>) =>
        new Promise((resolve) => {
          answer = () => resolve(stores(...args))
        }),
    )
    await open()
    await pick()
    await act(async () => api.change({ thinkingLevel: 'low' }))
    await act(async () => api.change({ speed: 'fast' }))
    await pick(opencode)
    await act(async () => api.change({ thinkingLevel: 'max' }))
    expect(pickHarness).toHaveBeenCalledTimes(1)
    await act(async () => answer())
    expect(pickHarness).toHaveBeenCalledTimes(2)
    expect(api.stored).toMatchObject({
      harness: 'opencode',
      thinkingLevel: 'max',
      speed: 'standard',
    })
  })

  it('changes with its model, effort and options, and keeps the rest', async () => {
    await open(pending('claude', { model: 'claude::opus' }))
    await act(async () => api.change({ model: 'claude::sonnet' }))
    await act(async () =>
      api.change({ modelOptions: [{ id: 'thinking', value: true }] }),
    )
    expect(pickHarness).toHaveBeenLastCalledWith('s-1', 'claude', {
      model: 'claude::sonnet',
      thinkingLevel: 'default',
      speed: 'standard',
      modelOptions: [{ id: 'thinking', value: true }],
      anyway: false,
    })
    // The same again is no change.
    await act(async () => api.change({ model: 'claude::sonnet' }))
    expect(pickHarness).toHaveBeenCalledTimes(2)
  })

  it('is taken back without a question', async () => {
    await open(pending('claude'))
    await act(async () => void api.takeBack())
    expect(pickHarness).toHaveBeenCalledExactlyOnceWith(
      's-1',
      'codex',
      undefined,
    )
    expect(api.stored).toBeNull()
    expect(document.querySelector('button')).toBeNull()
  })

  it('is stored for a gone worker only after a yes', async () => {
    pickHarness.mockResolvedValueOnce(refusal({ workerGone: true }))
    await open()
    await pick()
    // The picker makes room for the question.
    expect(onInterrupted).toHaveBeenCalledOnce()
    expect(api.stored).toBeNull()
    await press('Hand over anyway')
    expect(pickHarness).toHaveBeenLastCalledWith(
      's-1',
      'claude',
      expect.objectContaining({ model: OPUS.model, anyway: true }),
    )
    expect(api.stored?.harness).toBe('claude')
    expect(api.busy).toBe(false)
    // The yes holds for the same pick with another effort, not for a new one.
    await act(async () => api.change({ thinkingLevel: 'low' }))
    expect(pickHarness.mock.lastCall?.[2]).toMatchObject({ anyway: true })
    await pick(opencode)
    await act(async () => api.change({ thinkingLevel: 'low' }))
    expect(pickHarness.mock.lastCall?.[2]).toMatchObject({ anyway: false })
  })

  it('offers a new chat where this one can never go', async () => {
    pickHarness.mockResolvedValueOnce(refusal({ reason: 'not_switchable' }))
    await open()
    await pick()
    expect(onInterrupted).toHaveBeenCalledOnce()
    await press('New chat in Claude Code')
    expect(onNewChat).toHaveBeenCalledWith('claude', OPUS)
    expect(onNotice).not.toHaveBeenCalled()
    expect(api.busy).toBe(false)
  })

  it('that failed on the way is read again', async () => {
    pickHarness.mockResolvedValueOnce(refusal({ code: null }))
    vi.mocked(getSession).mockResolvedValue({
      harness: 'codex',
      metadata: { pending_handover: { harness: 'claude' } },
    } as never)
    await open()
    await pick()
    expect(onNotice).toHaveBeenCalledOnce()
    expect(api.stored?.harness).toBe('claude')
  })

  it('makes the picker close too when a change of it is refused', async () => {
    pickHarness.mockResolvedValueOnce(refusal({ code: 'unknown_model' }))
    await open(pending('claude'))
    await act(async () => api.change({ model: 'claude::gone' }))
    expect(onInterrupted).toHaveBeenCalledOnce()
  })

  it('gives what waited back before sending is possible, on a refusal and on a no', async () => {
    onNotStored.mockImplementation(() => expect(api.busy).toBe(true))
    pickHarness.mockResolvedValueOnce(refusal({ reason: 'turn_running' }))
    await open()
    await pick()
    expect(onNotStored).toHaveBeenCalledTimes(1)
    pickHarness.mockResolvedValueOnce(refusal({ workerGone: true }))
    await pick()
    // The question is open: a yes still sends it there.
    expect(onNotStored).toHaveBeenCalledTimes(1)
    await press('Cancel')
    expect(onNotStored).toHaveBeenCalledTimes(2)
    expect(api.busy).toBe(false)
  })

  it('asks again for a gone worker once the pick it was said for is gone', async () => {
    pickHarness.mockResolvedValueOnce(refusal({ workerGone: true }))
    await open()
    await pick()
    await press('Hand over anyway')
    // Another window takes it back, and picks the same agent again.
    await act(async () => edit({ sessionMetadata: {} }))
    await act(async () => edit(pending('claude')))
    await act(async () => api.change({ thinkingLevel: 'low' }))
    expect(pickHarness.mock.lastCall?.[2]).toMatchObject({ anyway: false })
  })

  it('that the harness doesn’t confirm is read again', async () => {
    pickHarness.mockResolvedValueOnce({ status: 'picked', pending: null })
    vi.mocked(getSession).mockResolvedValue({
      harness: 'claude',
      metadata: {},
    } as never)
    await open()
    await pick()
    expect(announce).not.toHaveBeenCalledWith('This chat stays with Codex.')
    expect(getSession).toHaveBeenCalledOnce()
    // It went there at once: what waited goes there too.
    expect(onNotStored).not.toHaveBeenCalled()
  })

  it('says why it was refused in the chat when the person has left it', async () => {
    let answer = (_result: HarnessPickResult) => {}
    pickHarness.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    await open()
    await pick()
    unmount()
    await act(async () => answer(refusal({ workerGone: true })))
    expect(onNotice).toHaveBeenCalledExactlyOnceWith('No.')
  })

  it('is not there for a harness that can’t wait', async () => {
    await open(pending('claude'), false)
    expect(api.enabled).toBe(false)
    expect(api.stored).toBeNull()
    expect(api.shown).toBeNull()
    expect(readEarlierPart).not.toHaveBeenCalled()
  })
})

describe('how much goes along', () => {
  const part = (messages: number) => ({
    text: 'x',
    cut: { messages, calls: 0, leftOut: 0 },
  })

  it('is asked for after a reload, and again when the chat has grown', async () => {
    vi.mocked(readEarlierPart).mockResolvedValueOnce(part(7))
    await open(pending('claude'))
    expect(readEarlierPart).toHaveBeenCalledExactlyOnceWith('s-1')
    expect(api.messages).toBe(7)
    const notice: Message = {
      id: 'n1',
      role: 'system',
      content: 'x',
      createdAt: 2,
    }
    await act(async () => edit({ messages: [message('e1'), notice] }))
    expect(readEarlierPart).toHaveBeenCalledOnce()
    let answer = (_part: ReturnType<typeof part>) => {}
    vi.mocked(readEarlierPart).mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve
      }),
    )
    await act(async () => edit({ messages: [message('e1'), message('e2')] }))
    // Seven was right for the chat as it was.
    expect(api.messages).toBeUndefined()
    await act(async () => answer(part(9)))
    expect(api.messages).toBe(9)
  })

  it('is not read for a pick that said it, and is left out when nobody knows', async () => {
    await open()
    await pick()
    expect(readEarlierPart).not.toHaveBeenCalled()
    unmount()
    vi.mocked(readEarlierPart).mockRejectedValue(new Error('down'))
    await open(pending('claude'))
    expect(api.messages).toBeUndefined()
    expect(readEarlierPart).toHaveBeenCalledOnce()
  })
})

describe('what a screen reader hears', () => {
  it('is said once when the pick comes and once when it goes', async () => {
    await open()
    await act(async () => edit(pending('claude')))
    expect(announce.mock.calls).toEqual([
      ['Handover pending. Claude Code gets this chat with your next message.'],
    ])
    // Another effort is no news.
    await act(async () => edit(pending('claude', { thinking_level: 'low' })))
    expect(announce).toHaveBeenCalledTimes(1)
    await act(async () => edit({ sessionMetadata: {} }))
    expect(announce).toHaveBeenLastCalledWith('This chat stays with Codex.')
    await act(async () => edit(pending('claude')))
    await act(async () => edit({ harness: 'claude', sessionMetadata: {} }))
    expect(announce).toHaveBeenLastCalledWith('Claude Code has this chat.')
    expect(announce).toHaveBeenCalledTimes(4)
  })

  it('is nothing for a pick that was there when the chat opened', async () => {
    await open(pending('claude'))
    expect(announce).not.toHaveBeenCalled()
  })

  it('starts with what the page first knows', async () => {
    await open(pending('claude'), false)
    await act(async () => setEnabled(true))
    expect(api.stored?.harness).toBe('claude')
    await act(async () => setEnabled(false))
    expect(announce).not.toHaveBeenCalled()
  })
})

describe('a send the harness refused', () => {
  const refused = (more: object) =>
    act(
      async () =>
        void api.sendRefused(
          { code: 'switch_refused', message: 'No.', ...more },
          'codex',
        ),
    )

  it('says why once, and leaves the pick as it is', async () => {
    await open(pending('claude'))
    await refused({ reason: 'agent_busy' })
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'No. Your message is back in the composer.',
    )
    expect(api.stored?.harness).toBe('claude')
    expect(onOpenPicker).not.toHaveBeenCalled()
  })

  it('does not repeat the reason that the chat’s own line gives', async () => {
    await open(pending('claude'))
    await refused({ reason: 'release_failed' })
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'Your message was not sent. It is back in the composer.',
    )
  })

  it('opens the picker for a model that is gone', async () => {
    await open(pending('claude'))
    await refused({ code: 'unknown_model' })
    expect(onNotice).toHaveBeenCalledOnce()
    expect(onOpenPicker).toHaveBeenCalledOnce()
  })

  it('offers to hand over anyway when the worker is gone by then', async () => {
    await open(pending('claude', { model: OPUS.model }))
    await refused({ reason: 'release_failed', workerGone: true })
    // Written down before the question, for whoever leaves without an answer.
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'No. Your message is back in the composer.',
    )
    await press('Hand over anyway')
    expect(pickHarness).toHaveBeenCalledWith(
      's-1',
      'claude',
      expect.objectContaining({ model: OPUS.model, anyway: true }),
    )
  })

  it('keeps an event that came while the chat was read again', async () => {
    let answer = (_meta: unknown) => {}
    vi.mocked(getSession).mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve as typeof answer
      }),
    )
    await open(pending('claude'))
    await refused({ code: 'harness_mismatch', pending: 'opencode' })
    await act(async () =>
      edit({ ...pending('opencode'), serverMetadataUpdatedAt: 9 }),
    )
    await act(async () => answer({ harness: 'claude', metadata: {} }))
    expect(api.stored?.harness).toBe('opencode')
    expect(onNotice.mock.lastCall?.[0]).toContain('goes to OpenCode now')
  })

  const session = (harness: string, picked?: string) =>
    vi.mocked(getSession).mockResolvedValue({
      harness,
      metadata: picked ? { pending_handover: { harness: picked } } : {},
    } as never)
  const mismatch = (more = {}) => refused({ code: 'harness_mismatch', ...more })

  it('shows what another window picked, and does not say that the chat moved', async () => {
    session('codex', 'claude')
    await open()
    await mismatch({ pending: 'claude' })
    expect(api.stored?.harness).toBe('claude')
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'The next message of this chat goes to Claude Code now. Your message was not sent: send it again.',
    )
  })

  it('drops a pick that only the chat still names', async () => {
    session('codex', 'claude')
    await open(pending('claude'))
    await mismatch()
    expect(api.stored).toBeNull()
  })

  it('says who has the chat after a Stop on the way', async () => {
    session('claude')
    await open(pending('claude'))
    await refused({ code: 'send_stopped', message: 'Stopped: not sent.' })
    expect(api.stored).toBeNull()
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'Stopped: not sent. It is back in the composer.',
    )
  })

  it('says that the chat stays when another window took the pick back', async () => {
    session('codex')
    await open(pending('claude'))
    await mismatch()
    expect(api.stored).toBeNull()
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'This chat stays with Codex. Your message was not sent: send it again.',
    )
  })

  it('follows a chat that another window handed over', async () => {
    session('opencode')
    await open(pending('claude'))
    await mismatch()
    expect(onNotice).toHaveBeenCalledExactlyOnceWith(
      'This chat now runs in OpenCode. Your message was not sent: send it again.',
    )
  })
})
