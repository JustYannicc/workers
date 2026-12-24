import { afterEach, expect, it } from 'vitest'
import type { Message } from '@/types/chat'
import {
  armFreshSession,
  freshSessionBack,
  freshSessionOnItsWay,
  freshSessionSent,
  settleFreshSessions,
  takeFreshSession,
} from './fresh-session'

const row = (id: string, role: 'user' | 'assistant' | 'system'): Message =>
  ({ id, role, content: '', createdAt: 0 }) as Message

afterEach(() => {
  takeFreshSession('c')
  settleFreshSessions('c', [row('m_fresh', 'system')])
})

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
  expect(takeFreshSession('c')).toBe(false)
  freshSessionBack('c', 'm')
  expect(freshSessionOnItsWay('c')).toBe(false)
  expect(takeFreshSession('c')).toBe(true)
})

// Prevents: a second fresh session after a lost answer, which ends the one
// that did start.
it('is let go of when a message that seemed lost shows up', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  settleFreshSessions('c', [row('m_fresh', 'system'), row('m', 'user')])
  expect(takeFreshSession('c')).toBe(false)
})

it('stays when the person asked for another one meanwhile', () => {
  freshSessionSent('c', 'm')
  freshSessionBack('c', 'm', true)
  armFreshSession('c')
  settleFreshSessions('c', [row('m_fresh', 'system')])
  expect(takeFreshSession('c')).toBe(true)
})
