// @vitest-environment jsdom
import { act } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { insertIntoComposer } from '@/lib/composer-insert'

/** A question never takes the composer from under the person's hands. */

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

import {
  answer,
  appended,
  arrives,
  ask,
  click,
  enter,
  field,
  isOpen,
  panels,
  place,
  rings,
  settle,
  settled,
  setUpTestChat,
  show,
  state,
  strike,
  type,
} from './chat-for-tests'

setUpTestChat(mocks)

// The guard's clock is the test's: on a busy machine a real wait runs over.
let now = 0
let timers: { run: () => void; at: number }[] = []
beforeEach(() => {
  const setTimer = globalThis.setTimeout
  now = Date.now()
  timers = []
  vi.spyOn(Date, 'now').mockImplementation(() => now)
  vi.stubGlobal('setTimeout', (run: () => void, ms = 0) => {
    // Up to the guard's 1.5 s; everything shorter than 100 ms runs as ever.
    if (ms < 100 || ms > 1500) return setTimer(run, ms)
    timers.push({ run, at: now + ms })
    // What Node's own timers have, for a request that starts meanwhile.
    return { ref: () => {}, unref: () => {}, refresh: () => {} }
  })
})
afterEach(() => vi.mocked(Date.now).mockRestore())
const jump = (ms: number) => {
  now += ms
  const due = timers.filter(({ at }) => at <= now)
  timers = timers.filter(({ at }) => at > now)
  for (const { run } of due) run()
}
/** The page runs, and nobody types. */
const pause = (ms: number) =>
  act(async () => {
    for (let left = ms; left > 0; left -= 100) jump(Math.min(left, 100))
  })
/** The page is stuck: the time goes by, and it hears of nothing. */
const stall = (ms: number) => act(async () => jump(ms))

describe('a question that arrives while the person types', () => {
  it('waits until they pause, and the message is set aside whole', async () => {
    await show()
    await strike('t')
    await arrives(ask())
    expect(panels()).toHaveLength(0)
    await pause(900)
    await type('half a thought, and the rest')
    await strike('t')
    await pause(900)
    // 1.8 s after it arrived, 0.9 s after the last key.
    expect(panels()).toHaveLength(0)
    expect(field().textContent).toBe('half a thought, and the rest')
    await pause(800)
    expect(panels()).toHaveLength(1)
    expect(field().textContent).toBe('')
    expect(state.draft).toBe('half a thought, and the rest')
  })

  it.each([1600, 5000])(
    'waits although the page was stuck for %i ms: nobody paused',
    async (ms) => {
      await show()
      await strike('t')
      await stall(ms)
      await arrives(ask())
      expect(panels()).toHaveLength(0)
      // Held already, and stuck once more.
      await stall(ms)
      expect(panels()).toHaveLength(0)
      await type('half a thought, and the rest')
      expect(state.draft).toBe('half a thought, and the rest')
      await strike('t')
      await pause(1500)
      expect(panels()).toHaveLength(1)
    },
  )

  it('is not answered by an Enter from before it was there', async () => {
    await show()
    const early = new KeyboardEvent('keydown', {
      key: 'Enter',
      code: 'Enter',
      keyCode: 13,
      bubbles: true,
      cancelable: true,
    })
    // As browsers stamp it; jsdom counts from another start.
    Object.defineProperty(early, 'timeStamp', { value: performance.now() })
    await arrives(ask())
    await type('a fig')
    await act(async () => void field().dispatchEvent(early))
    expect(answer).not.toHaveBeenCalled()
    await enter()
    expect(answer).toHaveBeenCalledTimes(1)
  })

  it('answered here, lets the next message go without a pause', async () => {
    await show()
    await arrives(ask())
    await type('a fig')
    await enter()
    expect(panels()).toHaveLength(0)
    await strike('g')
    await pause(600)
    await type('the next message')
    await strike('e')
    await enter()
    expect(appended).toHaveBeenCalledTimes(1)
  })

  it('that closes before it was shown lets go what a page sent meanwhile', async () => {
    await show()
    await strike('t')
    await arrives(ask())
    await act(async () =>
      insertIntoComposer('Start the tour', { submit: true }),
    )
    expect(appended).not.toHaveBeenCalled()
    settle('q1', { outcome: 'withdrawn' })
    await rings()
    await pause(600)
    expect(appended.mock.calls.map((call) => call[1].content)).toContain(
      'Start the tour',
    )
  })

  it('comes when the person sends, and their message stays unsent', async () => {
    await show()
    await strike('t')
    await arrives(ask())
    await enter(0, { shiftKey: true })
    expect(panels()).toHaveLength(0)
    await type('half a thought, whole now')
    await enter()
    // Sent now, the harness would take it for the answer.
    expect(appended).not.toHaveBeenCalled()
    expect(isOpen('q1')).toBe(true)
    expect(panels()).toHaveLength(1)
    expect(field().textContent).toBe('')
    expect(state.draft).toBe('half a thought, whole now')
  })

  it('lets the message go when the question is a worker’s', async () => {
    await show()
    await strike('t')
    await arrives(ask({ deliverTo: 'claude-code' }))
    await enter()
    expect(appended.mock.calls[0][1].content).toBe('half a thought')
    expect(panels()).toHaveLength(1)
    expect(answer).not.toHaveBeenCalled()
  })

  it('keeps a page’s own message back, and leaves the box to the person', async () => {
    await show()
    await strike('t')
    await arrives(ask())
    await act(async () => {
      insertIntoComposer('Start the tour', { submit: true })
      insertIntoComposer('A picked element', { focus: false })
    })
    expect(panels()).toHaveLength(0)
    expect(appended).not.toHaveBeenCalled()
    expect(field().textContent).toContain('half a thought')
    expect(field().textContent).toContain('A picked element')
    expect(field().textContent).not.toContain('Start the tour')
  })

  it('meets the guard one by one: a second one waits too', async () => {
    await show()
    await arrives(ask(), ask({ questionId: 'q2', askedAt: 2 }))
    expect(panels()).toHaveLength(1)
    await type('a fi')
    await strike('g')
    settle('q1', { outcome: 'withdrawn' })
    await rings()
    expect(panels()).toHaveLength(0)
    expect(field().textContent).toContain('a fi')
    await pause(1500)
    expect(panels()).toHaveLength(1)
  })

  it('that follows an answer comes at once', async () => {
    await show()
    await arrives(
      ask(),
      ask({ questionId: 'q2', askedAt: 2, questions: [place] }),
    )
    await type('a fig')
    await strike('g')
    await click('Submit answer')
    await settled()
    expect(panels()[0].textContent).toContain('Where?')
  })

  it('waits while a file is being picked for the message', async () => {
    await show()
    await strike('t')
    const input = document.querySelector('footer input[type=file]') as Element
    await act(async () => {
      input.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      field().dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    })
    await arrives(ask())
    await pause(5000)
    expect(panels()).toHaveLength(0)
    expect(input.isConnected).toBe(true)
    await act(async () => {
      input.dispatchEvent(new Event('cancel', { bubbles: true }))
    })
    await pause(1500)
    await pause(1500)
    expect(panels()).toHaveLength(1)
  })

  it('that closes under the person’s hands does not send their message', async () => {
    await show()
    await arrives(ask())
    await type('a fi')
    await strike('g')
    settle('q1', { outcome: 'withdrawn' })
    await rings()
    expect(field().textContent).toContain('half a thought')
    const footer = () => document.querySelector('footer')?.textContent
    expect(footer()).toContain('What you typed is with your message.')
    await enter()
    await pause(600)
    await strike('g')
    await pause(900)
    await enter()
    expect(appended).not.toHaveBeenCalled()
    expect(state.draft).toBe('half a thought\n\na fi')
    await pause(1500)
    await pause(1500)
    await enter()
    expect(appended).toHaveBeenCalledTimes(1)
    expect(footer()).not.toContain('What you typed is with your message.')
  })

  it('comes at once when they leave the box', async () => {
    await show()
    await strike('t')
    await arrives(ask())
    await act(async () => {
      field().dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    })
    expect(panels()).toHaveLength(1)
  })

  it('waits for a character still being composed', async () => {
    await show()
    await strike('t')
    const compose = (name: string) =>
      act(async () => {
        field().dispatchEvent(new CompositionEvent(name, { bubbles: true }))
      })
    await compose('compositionstart')
    await arrives(ask())
    await pause(1700)
    expect(panels()).toHaveLength(0)
    await compose('compositionend')
    await pause(1600)
    expect(panels()).toHaveLength(1)
  })
})
