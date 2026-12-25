// @vitest-environment jsdom
import { act } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'

/** What belongs to a message stays out of the box while it holds an answer. */

const mocks = vi.hoisted(() => ({
  ctx: null as Record<string, unknown> | null,
}))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({ call: async () => null }),
}))
vi.mock('@/lib/conversations-context', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversationsCtxOptional: () => mocks.ctx,
}))
vi.mock('../ChatAside', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ChatAside: () => null,
}))
vi.mock('../MessageList', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  MessageList: () => null,
}))

import { connectStoredDrafts, holdComposerPlace } from '@/lib/composer-place'
import {
  isSendLocked,
  toggleSendLock,
} from '../composer/send-lock/send-lock-store'
import {
  appended,
  arrives,
  ask,
  button,
  chat,
  enter,
  field,
  panels,
  rings,
  sent,
  settle,
  settled,
  setUpTestChat,
  show,
  state,
  type,
} from './chat-for-tests'

setUpTestChat(mocks)
afterEach(() => {
  if (isSendLocked(chat.id)) toggleSendLock(chat.id)
})

const answered = (other: string) => [[{ header: 'Tree', other }]]

it('sends an answer while sending messages is locked', async () => {
  toggleSendLock(chat.id)
  await show()
  expect(button('sending is locked').disabled).toBe(true)
  await arrives(ask())
  expect(button('Lock sending')).toBeUndefined()
  await type('a fig')
  await enter()
  expect(sent()).toEqual(answered('a fig'))
  // The message it came over is as locked as before.
  expect(panels()).toHaveLength(0)
  expect(button('sending is locked').disabled).toBe(true)
})

it('takes a command for the words of the answer', async () => {
  await show()
  await arrives(ask())
  await type('/clear the table')
  await enter()
  expect(sent()).toEqual(answered('/clear the table'))
})

it('keeps a long text that is pasted, where an answer takes no files', async () => {
  // What the old editor asks of a paste and jsdom doesn't have.
  vi.stubGlobal('ClipboardEvent', Event)
  vi.stubGlobal('DragEvent', class extends Event {})
  await show()
  await arrives(ask({ takesFiles: false }))
  const long = 'a long line of words\n'.repeat(2000)
  await act(async () => {
    const event = new Event('paste', { bubbles: true, cancelable: true })
    Object.defineProperty(event, 'clipboardData', {
      value: {
        files: [],
        items: [],
        types: ['text/plain'],
        getData: (type: string) => (type === 'text/plain' ? long : ''),
      },
    })
    field().dispatchEvent(event)
  })
  await settled()
  // As a file it would have gone to the message, with a word about it.
  expect(state.files).toEqual([])
  expect(appended).not.toHaveBeenCalled()
})

describe('dictation', () => {
  const connect = () =>
    connectStoredDrafts({
      text: (id) => (id === chat.id ? state.draft : null),
      places: () => undefined,
      write: (_id, text) => {
        state.draft = text
      },
    })

  it('begun in the message ends there, although a question came', async () => {
    const off = connect()
    await show()
    const place = holdComposerPlace(field())
    expect(place).not.toBeNull()
    await arrives(ask())
    await type('a fi')
    await act(async () => void place?.insert('and spoken words'))
    expect(field().textContent).toBe('a fi')
    expect(state.draft).toContain('half a thought')
    expect(state.draft).toContain('and spoken words')
    off()
  })

  it('finds no place in an answer, nor in another chat beside it', async () => {
    await show(chat, ['a', 'b'])
    await arrives(ask())
    expect(holdComposerPlace(field())).toBeNull()
  })
})

it('gives the message back with its file where it stood', async () => {
  state.draft = 'before and after'
  state.files = [
    { id: 'f1', name: 'plan.txt', type: 'text/plain', size: 1, offset: 7 },
  ] as typeof state.files
  await show()
  const whole = field().textContent
  expect(whole).toMatch(/before.*plan\.txt.*and after/)
  await arrives(ask())
  expect(field().textContent).not.toContain('plan.txt')
  await type('a fig')
  settle('q1', { outcome: 'withdrawn' })
  state.draft = 'before and after'
  await rings()
  await settled()
  expect(field().textContent).toContain('plan.txt')
  expect(field().textContent).toMatch(/before.*plan\.txt.*and after/)
})
