import type { ExtensionIii } from '@iii-dev/console-ui'
import { expect, it, vi } from 'vitest'
import { onChoice, onSpeechSettings } from './voice-events'

it('shares an observer until its last listener leaves and keeps events separate', () => {
  const off = vi.fn()
  const stop = vi.fn()
  const on = vi.fn((_id: string, _receive: (value: unknown) => void) => off)
  const observe = vi.fn(() => stop)
  const iii = { on, observe, browserId: 'tab' } as unknown as ExtensionIii
  const chat = vi.fn()
  const page = vi.fn()
  const leaveChat = onChoice(iii, chat)
  const leavePage = onChoice(iii, page)
  const leaveSettings = onSpeechSettings(iii, page)
  expect(observe).toHaveBeenCalledTimes(2)
  on.mock.calls[0][1]({ state: 'chosen' })
  expect(chat).toHaveBeenCalledOnce()
  expect(page).toHaveBeenCalledOnce()
  leaveChat()
  expect(stop).not.toHaveBeenCalled()
  on.mock.calls[0][1]({ state: 'failed' })
  expect(chat).toHaveBeenCalledOnce()
  expect(page).toHaveBeenCalledTimes(2)
  leavePage()
  expect(stop).toHaveBeenCalledOnce()
  leaveSettings()
  expect(stop).toHaveBeenCalledTimes(2)
  expect(off).toHaveBeenCalledTimes(2)
})
