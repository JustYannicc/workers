import { describe, expect, it } from 'vitest'
import {
  beforeTurn,
  clockTime,
  endsUnheard,
  needingYou,
  parseWaitingList,
  uncheckedWords,
  type WaitingEntry,
  workLine,
} from './waiting-list'

const NOW = new Date(2026, 11, 25, 13, 0).getTime()
const entry = (more: Partial<WaitingEntry> = {}): WaitingEntry => ({
  id: 'x',
  kind: 'command',
  state: 'waiting',
  canStop: true,
  askFirst: false,
  ...more,
})
const said = (...entries: WaitingEntry[]) => workLine(entries, NOW)

describe('the words of the row', () => {
  it('one thing goes by its name', () => {
    expect(said(entry({ title: 'Run the tests', sinceMs: 5 }))).toMatchObject({
      title: 'Waiting · Run the tests',
      sinceMs: 5,
    })
    expect(said(entry({ state: 'running', title: 'vite' }))?.title).toBe(
      'Running · vite',
    )
  })

  it('one thing nobody named goes by its kind', () => {
    expect(said(entry())?.title).toBe('Waiting on a command')
    expect(said(entry({ kind: 'observer' }))?.title).toBe('Waiting on an event')
    expect(said(entry({ kind: 'something new' }))?.title).toBe(
      'Waiting on a task',
    )
  })

  it('several are counted by kind, since the oldest', () => {
    const line = said(
      entry({ title: 'Build', sinceMs: 9 }),
      entry({ kind: 'subagent', title: 'Read the tests', sinceMs: 7 }),
      entry({ kind: 'subagent', title: 'Read the docs', sinceMs: 8 }),
    )
    expect(line?.title).toBe('Waiting on 2 sub-agents and 1 command')
    expect(line?.detail).toBe('Build, Read the tests, Read the docs')
    expect(line?.sinceMs).toBe(7)
  })

  it('a server beside what is waited for is not counted', () => {
    const line = said(
      entry({ kind: 'server', state: 'running', title: 'vite', sinceMs: 1 }),
      entry({ kind: 'subagent', title: 'Read the tests', sinceMs: 7 }),
    )
    expect(line?.title).toBe('Waiting · Read the tests')
    expect(line?.sinceMs).toBe(7)
  })

  it('a timer says until when', () => {
    const untilMs = new Date(2026, 11, 25, 14, 0).getTime()
    const line = said(
      entry({ kind: 'timer', title: 'check the build', untilMs, sinceMs: 1 }),
    )
    expect(line?.title).toBe(`Waiting until ${clockTime(untilMs, NOW)}`)
    expect(line?.detail).toBe('check the build')
    expect(line?.sinceMs).toBeUndefined()
  })

  it('stuck comes before what only runs along', () => {
    const line = said(
      entry({ state: 'running', title: 'vite' }),
      entry({ state: 'stuck', kind: 'observer', title: 'the build is done' }),
    )
    expect(line).toMatchObject({
      state: 'stuck',
      title: 'Stuck · the build is done',
    })
  })

  it('nothing is no line', () => {
    expect(said()).toBeNull()
    expect(said(entry({ state: 'needs_you' }))).toBeNull()
  })
})

it('a sub-agent that asks shows, unless the chat itself asks', () => {
  const child = entry({ state: 'needs_you', sessionId: 'child' })
  const own = entry({ state: 'needs_you', sessionId: 's1' })
  expect(needingYou([child, entry()], 's1')).toEqual([child])
  expect(needingYou([child, own], 's1')).toEqual([])
})

it('what the running turn started itself is left to the turn', () => {
  const old = entry({ id: 'old', sinceMs: 1 })
  const asks = entry({ id: 'asks', state: 'needs_you', sinceMs: 9 })
  const mine = entry({ id: 'mine', sinceMs: 9 })
  expect(beforeTurn([old, asks, mine], 5)).toEqual([old, asks])
})

it('only what ends unheard is read again and again', () => {
  expect(endsUnheard(entry())).toBe(true)
  expect(endsUnheard(entry({ kind: 'subagent' }))).toBe(false)
  expect(endsUnheard(entry({ kind: 'subagent', canStop: false }))).toBe(true)
  expect(endsUnheard(entry({ kind: 'timer' }))).toBe(false)
})

it('an answer is read as it is, and what is none is left out', () => {
  const list = parseWaitingList(
    {
      waiting: true,
      now_ms: 1_500,
      items: [
        {
          id: 'command:b1',
          kind: 'command',
          state: 'waiting',
          title: '  ',
          since_ms: 3,
          can_stop: true,
          ask_first: true,
        },
        { id: 'y', kind: 'timer', state: 'a new state' },
        null,
      ],
      unknown: ['commands', 7],
    },
    1_000,
  )
  expect(list.skewMs).toBe(500)
  expect(list.unknown).toEqual(['commands'])
  expect(list.entries).toEqual([
    entry({ id: 'command:b1', title: undefined, sinceMs: 3, askFirst: true }),
  ])
  expect(parseWaitingList(null, 1).entries).toEqual([])
})

it('what could not be checked is said', () => {
  expect(uncheckedWords(['commands'])).toBe(
    "Couldn't check background commands",
  )
  // Which of them are servers is not worth a sentence.
  expect(uncheckedWords(['servers'])).toBeNull()
})
