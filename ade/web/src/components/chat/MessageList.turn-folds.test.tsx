// @vitest-environment jsdom

import { act, type ComponentProps } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FunctionCallMessage, Message } from '@/types/chat'
import { MessageList } from './MessageList'

const call = (
  id: string,
  over: Partial<FunctionCallMessage> = {},
): FunctionCallMessage => ({
  id,
  role: 'function-call',
  functionId: 'garden::water',
  input: {},
  output: { ok: true },
  createdAt: 1,
  ...over,
})
const reply = (id: string, over: Record<string, unknown> = {}): Message => ({
  id,
  role: 'assistant',
  content: id,
  stopReason: 'end',
  createdAt: 9000,
  ...over,
})
const question: Message = {
  id: 'ask',
  role: 'user',
  content: 'Water the garden',
  createdAt: 0,
}
const steps = [
  question,
  reply('note', { stopReason: 'function_call', model: 'gpt-a' }),
  call('c1'),
  call('c2'),
]
const chat = [...steps, reply('answer', { model: 'gpt-a' })]

let container: HTMLDivElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // jsdom has no scrolling; a landing scrolls to its row.
  Element.prototype.scrollTo ??= () => {}
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})

afterEach(async () => {
  await act(() => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

const render = (
  messages: Message[],
  props: Partial<ComponentProps<typeof MessageList>> = {},
) => act(() => root.render(<MessageList messages={messages} {...props} />))
const row = (id: string) =>
  container.querySelector<HTMLElement>(`[data-message-row~="${id}"]`)
const line = () =>
  container.querySelector<HTMLButtonElement>('[data-fold-line] button')
const working = { turnVisualPhase: 'calling' } as const

describe('the way to an answer', () => {
  it('is a line that opens and closes', async () => {
    await render(chat)
    expect(line()?.textContent).toBe('Worked for 9s')
    expect(line()?.getAttribute('aria-expanded')).toBe('false')
    expect(row('note')).toBeNull()
    expect(row('c2')).toBeNull()
    expect(row('answer')).not.toBeNull()
    await act(() => line()?.click())
    expect(line()?.getAttribute('aria-expanded')).toBe('true')
    expect(row('note')).not.toBeNull()
    expect(row('c2')).not.toBeNull()
    await act(() => line()?.click())
    expect(row('note')).toBeNull()
  })

  it('answers to the command that expands the focused message', async () => {
    await render(chat)
    const toggle = '[data-message-action="toggle"]'
    expect(row('turn:ask')?.querySelector(toggle)).toBe(line())
  })

  it('folds when the answer is there', async () => {
    await render(steps, working)
    expect(line()).toBeNull()
    expect(row('c2')).not.toBeNull()
    await render(chat)
    expect(line()?.getAttribute('aria-expanded')).toBe('false')
    expect(row('c2')).toBeNull()
  })

  it('stays open where somebody opened a call', async () => {
    await render(steps, working)
    const toggle = '[data-message-action="toggle"]'
    await act(() => row('c2')?.querySelector<HTMLElement>(toggle)?.click())
    await render(chat)
    expect(line()?.getAttribute('aria-expanded')).toBe('true')
    expect(row('c2')).not.toBeNull()
    // Until it is closed, whatever comes after it.
    await act(() => line()?.click())
    expect(row('c2')).toBeNull()
    await render([...chat, { ...question, id: 'next' }], working)
    expect(row('c2')).toBeNull()
  })

  it('opens for a landing on a step, for good', async () => {
    const handled = vi.fn()
    await render(chat, { focusMessageId: 'c1', onFocusMessageHandled: handled })
    expect(handled).toHaveBeenCalledOnce()
    expect(row('c1')?.dataset.flash).toBe('true')
    await render(chat)
    expect(row('c1')).not.toBeNull()
  })

  it('leaves the calls that failed, each as itself', async () => {
    const failed = { output: { error: { kind: 'x', message: 'boom' } } }
    await render([
      question,
      call('c1'),
      call('f1', failed),
      call('f2', failed),
      call('c2'),
      reply('answer'),
    ])
    expect(line()).not.toBeNull()
    expect(row('c1')).toBeNull()
    const visible = Array.from(
      container.querySelectorAll('.chat-activity-item[data-visible="true"]'),
    ).map((item) =>
      item
        .querySelector('[data-message-row]')
        ?.getAttribute('data-message-row'),
    )
    expect(visible).toEqual(['f1', 'f2'])
    // tool-group.css draws no line that counts them.
    expect(
      container.querySelector('.chat-tool-group[data-kept]'),
    ).not.toBeNull()
  })

  it('names the model on the answer when the note that named it is folded', async () => {
    const named = (id: string) => /gpt.?a/i.test(row(id)?.textContent ?? '')
    await render(chat)
    expect(named('answer')).toBe(true)
    await act(() => line()?.click())
    expect(named('note')).toBe(true)
    expect(named('answer')).toBe(false)
  })

  it('is not folded where the steps are what is shown', async () => {
    await render(chat, { defaultOpenCalls: true })
    expect(line()).toBeNull()
    expect(row('c1')).not.toBeNull()
  })
})
