// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FunctionCallMessage, Message } from '@/types/chat'
import { MessageList } from './MessageList'

const call = (
  id: string,
  over: Partial<FunctionCallMessage> = {},
): Message => ({
  id,
  role: 'function-call',
  functionCallId: `call-${id}`,
  functionId: 'mail::send',
  input: {},
  output: { ok: true },
  createdAt: 1,
  ...over,
})
const held = call('held', {
  output: undefined,
  pendingApproval: true,
  answerAt: { name: 'Desk', href: 'https://desk.example.com/' },
})
const reply: Message = {
  id: 'reply',
  role: 'assistant',
  content: 'That covers those calls.',
  createdAt: 2,
}

let container: HTMLDivElement
let root: Root
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  Element.prototype.scrollTo ??= () => {}
  container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
})
afterEach(async () => {
  await act(() => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

// Following the link moves the batch along. Opening a call is a choice to keep
// the batch open.
it.each([
  ['[data-answer-at] a', 'false'],
  ['[data-message-id="done"] [data-message-action="toggle"]', 'true'],
])('a click on %s leaves the batch open: %s', async (target, open) => {
  const show = (messages: Message[]) =>
    act(() => root.render(<MessageList messages={messages} />))
  await show([call('done'), held, call('last')])
  const link = container.querySelector<HTMLElement>(target)
  expect(link).not.toBeNull()
  await act(() => link?.click())
  await show([call('done'), call('held'), call('last'), reply])
  const batch = container.querySelector('[data-function-call-group]')
  expect(batch?.getAttribute('data-expanded')).toBe(open)
})
