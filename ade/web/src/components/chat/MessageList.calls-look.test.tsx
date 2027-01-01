// @vitest-environment jsdom
/** The look chosen for calls (`lib/chat-calls.ts`) in a chat. */
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { chatCalls, OWN_CALLS } from '@/lib/chat-calls'
import type { FunctionCallMessage } from '@/types/chat'
import { MessageList } from './MessageList'

const call = (
  id: string,
  extra: Partial<FunctionCallMessage> = {},
): FunctionCallMessage => ({
  id,
  role: 'function-call',
  functionId: 'demo::list',
  description: 'List the files',
  input: {},
  output: { ok: true },
  durationMs: 2,
  createdAt: 0,
  ...extra,
})

let container: HTMLDivElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  Element.prototype.scrollTo ??= () => {}
  container = document.createElement('div')
  document.body.append(container)
  root = createRoot(container)
})

afterEach(async () => {
  await act(() => chatCalls.choose(OWN_CALLS.key))
  await act(() => root.unmount())
  container.remove()
  vi.unstubAllGlobals()
})

const line = (id: string) =>
  container.querySelector(
    `.chat-tool-row[data-message-id="${id}"] .chat-tool-row__main`,
  )?.innerHTML

it('draws the calls of a chat, but not the one that waits', async () => {
  const waits = { pendingApproval: true, output: undefined }
  await act(() =>
    root.render(
      <MessageList messages={[call('a'), call('b', waits)]} defaultOpenCalls />,
    ),
  )
  const group = container.querySelector('.chat-tool-group')
  const before = { done: line('a'), waiting: line('b') }
  expect(before.done).toBeDefined()
  expect(before.waiting).toBeDefined()
  expect(group?.hasAttribute('data-calls-look')).toBe(false)

  await act(() => chatCalls.choose('ade:log'))
  expect(group?.getAttribute('data-calls-letters')).toBe('mono')
  expect(group?.getAttribute('data-calls-height')).toBe('low')
  expect(group?.getAttribute('data-calls-failed')).toBe('color')
  expect(line('a')).toContain('chat-tool-row__time')
  expect(line('b')).toBe(before.waiting)

  await act(() => chatCalls.choose(OWN_CALLS.key))
  expect(line('a')).toBe(before.done)
  expect(group?.hasAttribute('data-calls-letters')).toBe(false)
})
