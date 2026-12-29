import { describe, expect, it } from 'vitest'
import { isPersonQueuedRow, isTakenBackByStop } from './queued-strip'

describe('isPersonQueuedRow', () => {
  it('keeps a direct row (a person on this tab or another)', () => {
    expect(isPersonQueuedRow({ channel: 'direct' })).toBe(true)
  })

  it('keeps a row from a harness that predates the channel field', () => {
    expect(isPersonQueuedRow({})).toBe(true)
    expect(isPersonQueuedRow({ channel: undefined })).toBe(true)
  })

  it('hides the harness talking to the agent', () => {
    expect(isPersonQueuedRow({ channel: 'notification' })).toBe(false)
    expect(isPersonQueuedRow({ channel: 'invoked-agent' })).toBe(false)
  })

  it('hides a notification an older harness marks without a channel', () => {
    expect(isPersonQueuedRow({ origin: { notification: true } })).toBe(false)
    expect(isPersonQueuedRow({ id: 'e_notify_abc' })).toBe(false)
    expect(isPersonQueuedRow({ id: 'e_fire_abc' })).toBe(false)
    expect(isPersonQueuedRow({ id: 'msg-1', origin: {} })).toBe(true)
  })
})

describe('isTakenBackByStop', () => {
  const sender = { kind: 'session', sessionId: 's_other' } as const

  it("leaves another chat's message in the queue, though the strip shows it", () => {
    const row = { id: 'e_q1', channel: 'direct', sender } as const
    expect(isPersonQueuedRow(row)).toBe(true)
    expect(isTakenBackByStop(row)).toBe(false)
  })

  it("takes back the person's rows, and nothing of the harness", () => {
    expect(isTakenBackByStop({ channel: 'direct' })).toBe(true)
    expect(isTakenBackByStop({})).toBe(true)
    expect(isTakenBackByStop({ channel: 'notification' })).toBe(false)
  })
})
