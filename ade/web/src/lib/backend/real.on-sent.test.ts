import { beforeEach, expect, it, vi } from 'vitest'

const call = vi.hoisted(() => vi.fn())
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    call,
    browserId: 'b',
    on: () => () => {},
    observe: (
      _source: unknown,
      _target: string,
      _options: unknown,
      onState?: (state: string) => void,
    ) => {
      onState?.('active')
      return () => {}
    },
    registerFunction: () => ({ unregister: () => {} }),
    registerTrigger: () => ({ unregister: () => {} }),
    addConnectionStateListener: (listener: (state: string) => void) => {
      listener('connected')
      return () => {}
    },
  }),
}))

import { realBackend } from './real'

let answer: { resolve: (v: unknown) => void; reject: (e: Error) => void }
beforeEach(() => {
  call.mockReset().mockImplementation((id: string) =>
    id === 'harness::send'
      ? new Promise((resolve, reject) => {
          answer = { resolve, reject }
        })
      : Promise.resolve({}),
  )
})

/** Sends, and stops while the harness has not answered. */
async function sendAndStop() {
  const onSendEnded = vi.fn()
  const controller = new AbortController()
  const events = realBackend.stream('hi', 'openai::one' as never, {
    sessionId: 's-1',
    messageId: 'm-1',
    signal: controller.signal,
    onSendEnded,
  })
  const over = events[Symbol.asyncIterator]().next()
  await vi.waitFor(() =>
    expect(call).toHaveBeenCalledWith('harness::send', expect.anything()),
  )
  controller.abort()
  await over
  expect(onSendEnded).not.toHaveBeenCalled()
  return onSendEnded
}
const settled = () => new Promise((resolve) => setTimeout(resolve))

it('says that the harness has the message, also after a Stop', async () => {
  const onSendEnded = await sendAndStop()
  answer.resolve({ session_id: 's-1', turn_id: 't-1', accepted: true })
  await settled()
  expect(onSendEnded).toHaveBeenCalledExactlyOnceWith(null)
})

it('does not say so of a message that was refused', async () => {
  const onSendEnded = await sendAndStop()
  answer.reject(new Error('down'))
  await settled()
  expect(onSendEnded).toHaveBeenCalledExactlyOnceWith(expect.any(Error))
})
