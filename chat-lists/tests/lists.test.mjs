import assert from 'node:assert/strict'
import test from 'node:test'
import { page, sections, visibleChats } from '../ui/src/lists.ts'

const chat = (id, updatedAt, extra = {}) => ({
  id,
  state: 'idle',
  parentId: null,
  archived: false,
  pinned: false,
  updatedAt,
  ...extra,
})

test('each chat state appears once, in the right section and in section order', () => {
  const states = ['idle', 'waiting', 'finished', 'working', 'failed', 'needs-you']
  const chats = states.map((state, index) => chat(state, 10 - index, { state }))
  assert.deepEqual(
    sections(chats).map(({ title, chats }) => [title, chats.map((c) => c.id)]),
    [
      ['Needs you', ['needs-you']],
      ['Failed', ['failed']],
      ['Working', ['working']],
      ['Done', ['finished']],
      ['Waiting', ['waiting']],
      ['Earlier', ['idle']],
    ],
  )
})

test('other states go to Earlier and empty sections are omitted', () => {
  const chats = [chat('new', 1, { state: 'another-state' })]
  assert.deepEqual(sections(chats), [{ state: 'idle', title: 'Earlier', chats }])
})

test('neither list shows archived chats or sub-agents, even when pinned', () => {
  const chats = [chat('child', 2, { parentId: 'main', pinned: true }), chat('old', 1, { archived: true, pinned: true })]
  assert.deepEqual(visibleChats(chats), [])
  assert.deepEqual(sections(chats), [])
})

test('pins come first and each set is newest first, without changing the input', () => {
  const old = chat('old', 1, { pinned: true })
  const recent = chat('recent', 3, { pinned: true })
  const middle = chat('middle', 2)
  const latest = chat('latest', 4)
  const failed = chat('failed', 0, { state: 'failed' })
  const chats = Object.freeze([middle, old, latest, failed, recent])
  assert.deepEqual(visibleChats(chats), [recent, old, latest, middle, failed])
  assert.deepEqual(sections(chats), [
    { state: 'failed', title: 'Failed', chats: [failed] },
    { state: 'idle', title: 'Earlier', chats: [recent, old, latest, middle] },
  ])
})

test('each step shows up to 50 more and counts all remaining chats', () => {
  const chats = Array.from({ length: 103 }, (_, i) => chat(String(i), i))
  assert.deepEqual(page(chats, 1), { rows: chats.slice(0, 50), remaining: 53 })
  assert.deepEqual(page(chats, 2), { rows: chats.slice(0, 100), remaining: 3 })
  assert.deepEqual(page(chats, 3), { rows: chats, remaining: 0 })
  assert.equal(page(chats.slice(0, 50), 1).remaining, 0)
  assert.deepEqual(page([], 1), { rows: [], remaining: 0 })
})
