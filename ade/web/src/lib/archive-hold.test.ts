import { expect, it } from 'vitest'
import { archiveHold } from '@/lib/archive-hold'
import { AWAITING_ANSWER_REASON } from '@/lib/chat-activity'
import type { ConvNode } from '@/lib/conversation-tree'
import type { Conversation } from '@/types/chat'

const node = (
  extra: Partial<Conversation>,
  ...children: ConvNode[]
): ConvNode => ({
  conversation: {
    id: 'c',
    title: 'c',
    model: null,
    messages: [],
    createdAt: 1,
    updatedAt: 1,
    ...extra,
  },
  children,
  depth: 0,
})

it('is held by work, its own or a sub-agent’s', () => {
  expect(archiveHold(node({ status: 'working' }))).toBe('work')
  const done = node({ status: 'done' }, node({ status: 'done' }))
  expect(archiveHold(done)).toBeUndefined()
  const below = node({}, node({}, node({ status: 'working' })))
  expect(archiveHold(below)).toBe('work')
})

it('asks when it waits for the person, unless something still works', () => {
  const held = node({ status: 'working', needsYou: 'approval' })
  expect(archiveHold(held)).toBe('asks')
  const question = { status: 'done', statusReason: AWAITING_ANSWER_REASON }
  expect(archiveHold(node(question as Partial<Conversation>))).toBe('asks')
  expect(archiveHold(node({}, held))).toBe('asks')
  expect(archiveHold(node({}, held, node({ status: 'working' })))).toBe('work')
})

it('does not wait for an observer, or for a failure', () => {
  const waitingOn = { observers: 1, labels: [] }
  expect(archiveHold(node({ status: 'done', waitingOn }))).toBeUndefined()
  expect(archiveHold(node({ status: 'error' }))).toBeUndefined()
})
