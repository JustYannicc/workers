// @vitest-environment jsdom

import { act, type ComponentProps, StrictMode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { type ChatDetail, saveChatDetail } from '@/lib/chat-detail'
import type { FunctionCallMessage, Message } from '@/types/chat'
import { MessageList } from './MessageList'

const call = (
  id: string,
  over: Partial<FunctionCallMessage> = {},
): FunctionCallMessage => ({
  id,
  role: 'function-call',
  functionCallId: `fc-${id}`,
  functionId: 'garden::water',
  description: `Water ${id}`,
  input: {},
  output: { content: [], details: {} },
  createdAt: 0,
  ...over,
})
const exits = (id: string, code: number) =>
  call(id, {
    functionId: 'shell::exec',
    output: { content: [], details: { exit_code: code } },
  })
const ask: Message = { id: 'ask', role: 'user', content: 'Go', createdAt: 0 }
const reply: Message = {
  id: 'reply',
  role: 'assistant',
  content: 'All watered.',
  stopReason: 'end',
  createdAt: 0,
}

let container: HTMLDivElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // jsdom scrolls nothing.
  Element.prototype.scrollTo ??= () => {}
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})
afterEach(async () => {
  await act(() => root.unmount())
  container.remove()
  localStorage.clear()
  vi.unstubAllGlobals()
})

const render = (
  messages: Message[],
  detail: ChatDetail,
  props: Partial<ComponentProps<typeof MessageList>> = {},
) =>
  act(async () => {
    saveChatDetail(detail)
    root.render(
      <StrictMode>
        <MessageList messages={messages} {...props} />
      </StrictMode>,
    )
  })
/** The calls on screen, a folded batch's hidden rows left out. */
const calls = () =>
  [...container.querySelectorAll<HTMLElement>('[data-message-id]')]
    .filter((node) => !node.closest('[aria-hidden="true"]'))
    .map((node) => node.dataset.messageId)
const marker = () =>
  container.querySelector<HTMLButtonElement>('[data-hidden-steps]')

describe('the detail level in the message list', () => {
  const batch = [ask, call('a'), exits('b', 3), call('c'), call('d'), reply]

  it('folds as before at "all", and counts a command that exited nonzero', async () => {
    await render(batch, 'all')
    expect(calls()).toEqual(['d'])
    expect(marker()).toBeNull()
    expect(container.textContent).toContain('1 failed')
  })

  it('shows every failure of a batch, unfolded', async () => {
    await render([ask, exits('a', 1), exits('b', 2), call('c'), reply], 'zen')
    expect(calls()).toEqual(['a', 'b'])
    expect(container.textContent).toContain('2 failed')
  })

  it('leaves no batch when all of it is hidden, and opens it again', async () => {
    await render([ask, call('a'), call('b'), reply], 'hide-all')
    expect(container.querySelector('[data-function-call-group]')).toBeNull()
    expect(marker()?.textContent).toBe('Show 2 hidden steps')
    await act(async () => marker()?.click())
    expect(calls()).toEqual(['a', 'b'])
    expect(marker()?.textContent).toBe('Hide 2 steps')
    await act(async () => marker()?.click())
    expect(calls()).toEqual([])
  })

  it('stops following the tail while a turn it opened runs past it', async () => {
    await render([ask, call('a'), call('b'), reply], 'zen')
    const list = container.querySelector<HTMLElement>('[data-message-list]')
    const frame = () =>
      act(
        () => new Promise<void>((done) => requestAnimationFrame(() => done())),
      )
    // Taller than its pane, and not at the end.
    Object.defineProperty(list, 'scrollHeight', {
      configurable: true,
      value: 900,
    })
    await act(async () => marker()?.click())
    await frame()
    expect(list?.dataset.tailScroll).toBe('paused')
    // Closed again, all of it fits.
    Object.defineProperty(list, 'scrollHeight', {
      configurable: true,
      value: 0,
    })
    await act(async () => marker()?.click())
    await frame()
    expect(list?.dataset.tailScroll).toBe('following')
  })

  it('follows a change of the setting at once', async () => {
    await render(batch, 'all')
    await act(async () => saveChatDetail('zen'))
    expect(calls()).toEqual(['b'])
  })

  it('opens the turn of a message a jump lands on', async () => {
    const handled = vi.fn()
    await render(batch, 'zen', {
      focusMessageId: 'c',
      onFocusMessageHandled: handled,
    })
    expect(calls()).toEqual(['a', 'b', 'c', 'd'])
    expect(handled).toHaveBeenCalled()
  })

  it('says the agent works while its call is hidden', async () => {
    const running = [ask, call('a', { running: true, output: undefined })]
    const waiting = () =>
      container
        .querySelector('[data-model-waiting][data-active="true"]')
        ?.getAttribute('aria-label')
    await render(running, 'zen', { turnVisualPhase: 'calling' })
    expect(waiting()).toBe('calling a function')
    await render(running, 'all', { turnVisualPhase: 'calling' })
    expect(waiting()).toBeUndefined()
  })

  it('keeps an approval mounted when the call before it hides', async () => {
    const held = call('b', { pendingApproval: true, output: undefined })
    const approve = () =>
      container.querySelector('[data-approval-actions] button')
    await render(
      [ask, call('a', { running: true, output: undefined }), held],
      'hide-successful',
      { turnVisualPhase: 'calling', onResolveApproval: vi.fn() },
    )
    const before = approve()
    expect(before).not.toBeNull()
    await render([ask, call('a'), held], 'hide-successful', {
      turnVisualPhase: 'calling',
      onResolveApproval: vi.fn(),
    })
    expect(calls()).toContain('b')
    expect(approve()).toBe(before)
  })

  it('reads the results a page left out, and shows one it cannot read', async () => {
    const paged = {
      ...exits('e_1:0', 0),
      unloaded: true,
      output: undefined,
      resultEntryId: 'e_2',
    }
    const load = vi.fn(async () => false)
    await render([ask, paged, reply], 'all', { onLoadActivityEntries: load })
    expect(load).not.toHaveBeenCalled()
    await render([ask, paged, reply], 'zen', { onLoadActivityEntries: load })
    expect(load).toHaveBeenCalledExactlyOnceWith(['e_1', 'e_2'])
    expect(calls()).toEqual(['e_1:0'])
    await render([ask, exits('e_1:0', 0), reply], 'zen')
    expect(calls()).toEqual([])

    // A later read of the page leaves it out again: a new ask, not a failure.
    const again = vi.fn(async () => true)
    await render([ask, { ...paged }, reply], 'zen', {
      onLoadActivityEntries: again,
    })
    expect(again).toHaveBeenCalledOnce()
  })

  describe('how long a turn took', () => {
    const at = (seconds: number) => ({ createdAt: seconds * 1000 })
    const says = (step: number, seconds: number, content: string): Message => ({
      id: `e_t1_${step}_assistant`,
      role: 'assistant',
      content,
      ...at(seconds),
    })
    const asked: Message = { ...ask, ...at(10) }
    const watered = call('e_t1_0_assistant:1', at(12))
    const failed = { ...exits('e_t1_1_assistant:1', 1), ...at(20) }
    const worked = () =>
      [...container.querySelectorAll('[data-turn-worked]')].map(
        (node) => node.textContent,
      )
    const onMarker = () =>
      marker()?.parentElement?.querySelector('[data-turn-worked]') != null

    it('stands with the hidden steps, and on the batch once they show', async () => {
      const turn = [asked, watered, failed, says(2, 58, 'All watered.')]
      await render(turn, 'all')
      expect(worked()).toEqual(['Worked for 48s'])
      await render(turn, 'hide-all')
      expect(calls()).toEqual([failed.id])
      expect(worked()).toEqual(['Worked for 48s'])
      expect(onMarker()).toBe(true)
      await act(async () => marker()?.click())
      expect(worked()).toEqual(['Worked for 48s'])
      expect(onMarker()).toBe(false)
    })

    it('is not made up for a turn that was stopped in a hidden call', async () => {
      const stopped = [
        asked,
        failed,
        says(2, 30, 'I will try again.'),
        call('e_t1_3_assistant:1', at(40)),
      ]
      for (const detail of ['all', 'hide-successful', 'hide-all'] as const) {
        await render(stopped, detail)
        expect(calls()).toContain(failed.id)
        expect(worked()).toEqual([])
      }
      expect(marker()?.textContent).toBe('Show 1 hidden step')
    })
  })

  it('takes opening the steps for no new turn: a model only picked names nothing', async () => {
    const step: Message = {
      ...reply,
      id: 'step',
      content: 'Watering.',
      stopReason: 'function_call',
      model: 'gpt-6-astra',
    }
    const turn = [ask, step, call('a', { running: true, output: undefined })]
    const picked = (model: string) => ({
      composer: { agent: 'iii', model },
      turnVisualPhase: 'calling' as const,
    })
    const names = () => container.querySelectorAll('.chat-agent-name').length
    await render(turn, 'zen', picked('openai::gpt-6-astra'))
    await render(turn, 'zen', picked('openai::gpt-6-luna'))
    await act(async () => marker()?.click())
    expect(calls()).toContain('a')
    expect(names()).toBe(0)
  })
})
