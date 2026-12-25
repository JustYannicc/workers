// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { retryTurn } from '@/lib/backend/claude-accounts'
import { carryOn, dontWait, type LimitWait } from '@/lib/limit-waits'
import { type LimitWaitEntry, useLimitWaitEntry } from './use-limit-wait-entry'
import {
  resetLimitWaitsForTests,
  seedLimitWaitsForTests,
} from './use-limit-waits'

vi.mock('@/lib/limit-waits', () => ({ carryOn: vi.fn(), dontWait: vi.fn() }))
vi.mock('@/lib/backend/claude-accounts', () => ({ retryTurn: vi.fn() }))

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

let entry: LimitWaitEntry | null
let root: Root
function Row() {
  entry = useLimitWaitEntry('s1')
  return null
}
const say = (wait: LimitWait) => act(async () => seedLimitWaitsForTests([wait]))
const press = (action: 'dont-wait' | 'carry-on' | 'try-now') =>
  act(async () => entry?.press(action))
const offered = () => entry?.actions.map(({ action }) => action)

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Row />))
})
afterEach(async () => {
  await act(async () => root.unmount())
  resetLimitWaitsForTests()
  vi.clearAllMocks()
  vi.unstubAllGlobals()
})

describe('useLimitWaitEntry', () => {
  it('stays as it is after a press until the harness says something new', async () => {
    expect(entry).toBeNull()
    const wait = waiting()
    await say(wait)
    const line = entry?.line
    expect([entry?.untilMs, entry?.waits]).toEqual([wait.dueAtMs, true])
    await press('dont-wait')
    expect(dontWait).toHaveBeenCalledWith(wait)
    expect([entry?.line, entry?.busy]).toEqual([line, true])
    await press('try-now')
    expect(retryTurn).not.toHaveBeenCalled()

    const off = waiting({ state: 'off', dueAtMs: null })
    await say(off)
    expect([entry?.untilMs, entry?.waits, entry?.busy]).toEqual([
      null,
      false,
      false,
    ])
    expect(offered()).toEqual(['carry-on', 'try-now'])
    await press('carry-on')
    expect(carryOn).toHaveBeenCalledWith(off)
  })

  it('tries now, and says why when that was not possible', async () => {
    vi.mocked(retryTurn).mockRejectedValueOnce(new Error('No connection'))
    await say(waiting())
    await press('try-now')
    expect([entry?.error, entry?.busy]).toEqual(['No connection', false])
    await press('try-now')
    expect(retryTurn).toHaveBeenCalledTimes(2)
    expect(retryTurn).toHaveBeenLastCalledWith('s1')
    expect(entry?.error).toBeNull()
  })

  it('says nothing of a press that came second: the record shows who won', async () => {
    const late = Object.assign(new Error('changed'), { code: 'limit_changed' })
    vi.mocked(dontWait).mockRejectedValueOnce(late)
    await say(waiting())
    await press('dont-wait')
    expect([entry?.error, entry?.busy]).toEqual([null, true])
  })

  it('is gone while an answer runs, and offers nothing it could not keep', async () => {
    await say(waiting({ trying: true }))
    expect(entry).toBeNull()
    await say(waiting({ state: 'off', dueAtMs: null, canCarryOn: false }))
    expect(offered()).toEqual([])
  })
})
