import { afterEach, expect, it } from 'vitest'
import type { Message } from '@/types/chat'
import {
  armFreshSession,
  freshSessionBack,
  freshSessionOnItsWay,
  freshSessionSent,
  resetFreshSessionsForTests,
  returnFreshSession,
  settleFreshSessions,
  takeFreshSession,
} from './fresh-session'

const row = (id: string, role: 'user' | 'assistant' | 'system'): Message =>
  ({ id, role, content: '', createdAt: 0 }) as Message

afterEach(resetFreshSessionsForTests)

it('is on its way until the chat shows the line, or an answer', () => {
  for (const shown of [
    [row('m_fresh', 'system')],
    [row('m', 'user'), row('a', 'assistant')],
  ]) {
    freshSessionSent('c', 'm')
    settleFreshSessions('c', [row('a0', 'assistant'), row('m', 'user')])
    expect(freshSessionOnItsWay('c')).toBe(true)
    settleFreshSessions('c', shown)
    expect(freshSessionOnItsWay('c')).toBe(false)
  }
})

it('comes back with its own message only', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'other')
  expect(takeFreshSession('c')).toBeNull()
  freshSessionBack('c', 'm')
  expect(freshSessionOnItsWay('c')).toBe(false)
  expect(takeFreshSession('c')).not.toBeNull()
})

// Prevents: a second fresh session after a lost answer, which ends the one
// that did start.
it('is let go of when a message that seemed lost shows up', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  settleFreshSessions('c', [row('m_fresh', 'system'), row('m', 'user')])
  expect(takeFreshSession('c')).toBeNull()
})

it('stays when the person asked for another one meanwhile', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  armFreshSession('c')
  settleFreshSessions('c', [row('m_fresh', 'system')])
  expect(takeFreshSession('c')).not.toBeNull()
})

// Prevents: a second fresh session, because the send in between was turned away
// and the chat forgot which message it was waiting for.
it('is not given back for a message that has arrived meanwhile', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  const taken = takeFreshSession('c')
  if (!taken) throw new Error('not armed')
  returnFreshSession('c', taken)
  settleFreshSessions('c', [row('m_fresh', 'system')])
  expect(takeFreshSession('c')).toBeNull()

  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  const again = takeFreshSession('c')
  if (!again) throw new Error('not armed')
  settleFreshSessions('c', [row('m_fresh', 'system')])
  returnFreshSession('c', again)
  expect(takeFreshSession('c')).toBeNull()
})
