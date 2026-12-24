// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { carryOn, dontWait, type LimitWait } from '@/lib/limit-waits'
import { LimitWaitBar } from './LimitWaitBar'

vi.mock('@/lib/limit-waits', () => ({ carryOn: vi.fn(), dontWait: vi.fn() }))

const HOUR = 3_600_000
const waiting = (patch: Partial<LimitWait> = {}): LimitWait => ({
  sessionId: 's1',
  turnId: 't1',
  state: 'waiting',
  resetsAtMs: Date.now() + HOUR,
  dueAtMs: Date.now() + HOUR,
  ownTry: false,
  trying: false,
  lastTriedAtMs: null,
  canCarryOn: true,
  ...patch,
})

let host: HTMLElement
let root: Root
const retry = vi.fn(async () => {})
const show = (wait: LimitWait) =>
  act(async () => root.render(<LimitWaitBar wait={wait} onRetry={retry} />))
const button = (action: string) =>
  host.querySelector<HTMLButtonElement>(`[data-limit-action="${action}"]`)
const press = (action: string) => act(async () => button(action)?.click())

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  host = document.createElement('div')
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

describe('LimitWaitBar', () => {
  it('stays as it is after a press until the harness says something new', async () => {
    const wait = waiting()
    await show(wait)
    const line = host.textContent
    await press('dont-wait')
    expect(dontWait).toHaveBeenCalledWith(wait)
    expect(host.textContent).toBe(line)
    expect(button('dont-wait')?.disabled).toBe(true)
    expect(button('try-now')?.disabled).toBe(true)

    await show(waiting({ state: 'off', dueAtMs: null }))
    expect(button('dont-wait')).toBeNull()
    expect(button('carry-on')?.disabled).toBe(false)
    await press('carry-on')
    expect(carryOn).toHaveBeenCalledTimes(1)
  })

  it('tries now, and says why when that was not possible', async () => {
    retry.mockRejectedValueOnce(new Error('No connection'))
    await show(waiting())
    await press('try-now')
    expect(host.querySelector('[role=alert]')?.textContent).toBe(
      'No connection',
    )
    expect(button('try-now')?.disabled).toBe(false)
    await press('try-now')
    expect(retry).toHaveBeenCalledTimes(2)
    expect(host.querySelector('[role=alert]')).toBeNull()
  })

  it('says nothing of a press that came second: the record shows who won', async () => {
    const late = Object.assign(new Error('changed'), { code: 'limit_changed' })
    vi.mocked(dontWait).mockRejectedValueOnce(late)
    await show(waiting())
    await press('dont-wait')
    expect(host.querySelector('[role=alert]')).toBeNull()
    expect(button('dont-wait')?.disabled).toBe(true)
  })

  it('is gone while an answer runs, and has no button it could not keep', async () => {
    await show(waiting({ trying: true }))
    expect(host.innerHTML).toBe('')
    await show(waiting({ state: 'off', dueAtMs: null, canCarryOn: false }))
    expect(host.querySelectorAll('button')).toHaveLength(0)
  })
})
