// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { LimitWaitEntry } from '@/hooks/use-limit-wait-entry'
import { useWaiting } from './use-waiting'
import { WaitingRow, type WaitingRowProps } from './WaitingRow'
import type { WaitingEntry, WaitingList } from './waiting-list'

let root: Root
let host: HTMLElement
let list: WaitingList
let ring = () => {}
const waitingList = vi.fn(async (_id: string) => list)
const stopWaiting = vi.fn(
  async (_id: string, _entry: string, _asked: boolean) => true,
)
const onOpenSession = vi.fn()
const onWaitingChanged = (_id: string, listener: () => void) => {
  ring = listener
  return () => {}
}
const entry = (more: Partial<WaitingEntry> = {}): WaitingEntry => ({
  id: 'command:b1',
  kind: 'command',
  state: 'waiting',
  title: 'Run the tests',
  sinceMs: Date.now() - 65_000,
  canStop: true,
  askFirst: false,
  ...more,
})
const has = (...entries: WaitingEntry[]) => {
  list = { entries, unknown: [], skewMs: 0 }
}

function Chat(more: Partial<WaitingRowProps>) {
  const waiting = useWaiting({
    conversationId: 's1',
    enabled: true,
    waitingList,
    onWaitingChanged,
    stopWaiting,
  })
  return (
    <WaitingRow
      conversationId="s1"
      waiting={waiting}
      limit={null}
      running={false}
      readOnly={false}
      onOpenSession={onOpenSession}
      {...more}
    />
  )
}
const pass = (ms = 0) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
const show = async (more: Partial<WaitingRowProps> = {}) => {
  await act(async () => root.render(<Chat {...more} />))
  await pass()
}
const lines = () =>
  [...host.querySelectorAll('[data-thread-now]')].map(
    (line) => line.textContent,
  )
const button = (name: string) =>
  [...document.querySelectorAll('button')].find(
    (each) => (each.getAttribute('aria-label') ?? each.textContent) === name,
  )
const isOff = (name: string) =>
  button(name)?.getAttribute('aria-disabled') === 'true'
const click = async (name: string) => {
  const target = button(name)
  if (!target) throw new Error(`no button ${name}`)
  await act(async () => target.click())
  await pass()
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  has()
  waitingList.mockReset().mockImplementation(async () => list)
  stopWaiting.mockReset().mockResolvedValue(true)
  onOpenSession.mockReset()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('a chat with nothing going on has no row', async () => {
  await show()
  expect(host.textContent).toBe('')
})

it('says what it waits for with a clock, and goes when it ends', async () => {
  has(entry())
  await show()
  expect(lines()[0]).toContain('Waiting · Run the tests')
  expect(lines()[0]).toContain('1:05')
  // The clock stands outside the text that is read out.
  expect(host.querySelector('[dir="auto"]')?.textContent).toBe(
    'Waiting · Run the tests',
  )
  has()
  // Nobody rings when a command ends: the row looks by itself.
  await pass(5_000)
  expect(host.textContent).toBe('')
  const reads = waitingList.mock.calls.length
  await pass(60_000)
  expect(waitingList).toHaveBeenCalledTimes(reads)
  has(entry({ kind: 'timer', id: 'observer:t' }))
  await act(async () => ring())
  await pass()
  expect(lines()).toHaveLength(1)
})

it('a reading that fails leaves what was known', async () => {
  has(entry())
  await show()
  waitingList.mockRejectedValue(new Error('connection lost'))
  await act(async () => ring())
  await pass()
  expect(lines()).toHaveLength(1)
})

it('Details name each thing, open a sub-agent and stop one entry', async () => {
  const child = entry({
    id: 'agent:c1',
    kind: 'subagent',
    title: 'Read the docs',
    sessionId: 'c1',
  })
  has(entry(), child)
  await show()
  await click('Details')
  expect(host.querySelectorAll('[data-waiting-entry]')).toHaveLength(2)
  await click('Read the docs')
  expect(onOpenSession).toHaveBeenCalledExactlyOnceWith('c1')
  await click('Stop Read the docs')
  expect(stopWaiting).toHaveBeenCalledExactlyOnceWith('s1', 'agent:c1', false)
})

it('Stop ends what it promises: no server, and nothing that wants a question', async () => {
  has(
    entry(),
    entry({ id: 'command:v', kind: 'server', state: 'running', title: 'vite' }),
    entry({ id: 'command:o', askFirst: true, title: 'theirs' }),
  )
  await show()
  await click('Stop Run the tests')
  expect(stopWaiting.mock.calls).toEqual([['s1', 'command:b1', false]])
})

it('asks before it ends something iii did not start', async () => {
  has(entry({ askFirst: true, kind: 'server', title: 'vite' }))
  await show()
  await click('Details')
  await click('Stop vite')
  expect(stopWaiting).not.toHaveBeenCalled()
  expect(document.body.textContent).toContain('Stop vite?')
  const confirm = [
    ...document.querySelectorAll<HTMLButtonElement>(
      '[role="alertdialog"] button',
    ),
  ].find((each) => each.textContent === 'Stop')
  await act(async () => confirm?.click())
  await pass()
  expect(stopWaiting).toHaveBeenCalledExactlyOnceWith('s1', 'command:b1', true)
})

it('says why a Stop did nothing, and can be pressed again', async () => {
  has(entry())
  stopWaiting.mockRejectedValue(new Error('no such job'))
  await show()
  await click('Stop Run the tests')
  expect(lines()[0]).toContain("Couldn't stop: no such job")
  expect(isOff('Stop Run the tests')).toBe(false)
})

it('a Stop that takes its time can be pressed again after ten seconds', async () => {
  has(entry())
  await show()
  await click('Stop Run the tests')
  expect(isOff('Stopping Run the tests')).toBe(true)
  await pass(10_000)
  expect(isOff('Stop Run the tests')).toBe(false)
})

it("while a turn runs only older work shows, and its Stop is the turn's", async () => {
  const now = Date.now()
  has(
    entry({ sinceMs: now - 9_000 }),
    entry({ id: 'command:b2', sinceMs: now, title: 'this turn' }),
  )
  list.turnStartedMs = now - 5_000
  await show({ running: true })
  expect(lines()).toHaveLength(1)
  expect(lines()[0]).toContain('Waiting · Run the tests')
  expect(isOff('Stop Run the tests')).toBe(true)
})

it('a sub-agent that asks comes first, and opens in one click', async () => {
  const asks = entry({
    id: 'q',
    kind: 'question',
    state: 'needs_you',
    title: 'Which tree?',
    sessionId: 'c1',
  })
  has(entry(), asks)
  await show()
  expect(host.querySelector('[role="alert"]')?.textContent).toBe(
    'A sub-agent asks you Which tree?',
  )
  expect(lines()).toHaveLength(2)
  await click('Open question')
  expect(onOpenSession).toHaveBeenCalledExactlyOnceWith('c1')
})

it('a server alone can be opened up and stopped', async () => {
  has(entry({ kind: 'server', state: 'running', title: 'vite' }))
  await show()
  expect(lines()[0]).not.toContain('Stop')
  // jsdom knows no styles: the class is what would hide it.
  expect(button('Details')?.className).not.toContain('hidden')
  await click('Details')
  await click('Stop vite')
  expect(stopWaiting).toHaveBeenCalledOnce()
})

it('a Stop that failed is forgotten with what it was for', async () => {
  has(entry(), entry({ id: 'command:b2', title: 'Build' }))
  stopWaiting.mockImplementation(async (_id, id) => {
    if (id === 'command:b1') throw new Error('no such job')
    return true
  })
  await show()
  await click('Stop 2 commands')
  expect(lines()[0]).toContain("Couldn't stop: no such job")
  has(entry({ id: 'command:b2', title: 'Build' }))
  await pass(5_000)
  expect(lines()[0]).toContain('Waiting · Build')
  expect(lines()[0]).not.toContain("Couldn't stop")
})

it('says why, when a worker only finds out later', async () => {
  has(entry({ stopError: 'no process of it was found' }))
  await show()
  expect(lines()[0]).toContain("Couldn't stop: no process of it was found")
})

it('looks again when somebody could not answer, and when a timer is overdue', async () => {
  list = { entries: [], unknown: ['commands'], skewMs: 0 }
  await show()
  list = { entries: [], unknown: [], skewMs: 0 }
  await pass(30_000)
  expect(host.textContent).toBe('')
  const timer = entry({ kind: 'timer', untilMs: Date.now() + 60_000 })
  has(timer)
  await act(async () => ring())
  await pass()
  expect(lines()[0]).toContain('Waiting until')
  has({ ...timer, state: 'stuck' })
  await pass(122_000)
  expect(lines()[0]).toContain('Stuck')
})

it('names each sub-agent that asks once, and each opens', async () => {
  const asks = (id: string, sessionId: string) =>
    entry({ id, sessionId, kind: 'approval', state: 'needs_you', title: id })
  has(asks('a', 'c1'), asks('b', 'c1'), asks('c', 'c2'))
  await show()
  expect(lines()[0]).toContain('2 sub-agents need you a, c')
  await click('c')
  expect(onOpenSession).toHaveBeenCalledExactlyOnceWith('c2')
})

it('Stop names what it ends, and so does each in Details', async () => {
  const child = { kind: 'subagent', sessionId: 'c1' }
  has(
    entry({ ...child, id: 'agent:c1', title: 'Read the docs' }),
    entry(),
    entry({ id: 'command:v', kind: 'server', state: 'running', title: 'vite' }),
  )
  await show()
  await click('Details')
  // The server runs on, so the name leaves it out.
  expect(button('Stop 1 sub-agent and 1 command')).toBeDefined()
  await click('Stop Read the docs')
  expect(isOff('Stopping Read the docs')).toBe(true)
  has(entry({ title: undefined }))
  await act(async () => ring())
  await pass()
  expect(button('Stop command')).toBeDefined()
})

it('who may only read sees it without Stop', async () => {
  has(entry())
  await show({ readOnly: true })
  expect(lines()[0]).not.toContain('Stop')
  await click('Details')
  expect(button('Stop Run the tests')).toBeUndefined()
})

it('says what could not be checked, never nothing', async () => {
  list = { entries: [], unknown: ['commands'], skewMs: 0 }
  await show()
  expect(lines()).toEqual(["Couldn't check background commands"])
})

it('a usage limit stands in the row with its buttons', async () => {
  const press = vi.fn(async () => {})
  const limit: LimitWaitEntry = {
    line: 'Usage limit reached. Carries on at 23:00',
    waits: true,
    untilMs: 1,
    actions: [
      { action: 'dont-wait', label: "Don't wait" },
      { action: 'try-now', label: 'Try now' },
    ],
    busy: false,
    error: null,
    press,
  }
  await show({ limit })
  expect(lines()[0]).toContain('Usage limit reached. Carries on at 23:00')
  await click('Try now')
  expect(press).toHaveBeenCalledExactlyOnceWith('try-now')
  // The harness answers: other buttons, and the keyboard keeps its place.
  button("Don't wait")?.focus()
  await show({ limit: { ...limit, busy: true } })
  expect(isOff('Try now')).toBe(true)
  await show({
    limit: {
      ...limit,
      line: 'Usage limit reached. Back at 23:00',
      actions: [{ action: 'carry-on', label: 'Carry on at 23:00' }],
      error: 'The harness did not answer.',
    },
  })
  expect(document.activeElement).toBe(button('Carry on at 23:00'))
  expect(host.querySelector('[role="status"]')?.textContent).toBe(
    'Usage limit reached. Back at 23:00',
  )
  expect(host.querySelector('[role="alert"]')?.textContent).toBe(
    'The harness did not answer.',
  )
})

// Prevents: the same approval twice at the end of the chat, as a card and as a line that
// only opens the sub-agent's chat with that card.
it('says nothing of an approval whose card stands in the chat', async () => {
  const needs = (kind: WaitingEntry['kind']) =>
    entry({ id: kind, kind, state: 'needs_you', title: 'Ask', sessionId: 's2' })
  has(needs('approval'))
  await show()
  expect(lines()[0]).toContain('A sub-agent needs your approval')
  await show({ approvalsHere: new Set(['s2']) })
  expect(host.textContent).toBe('')
  has(needs('question'))
  await act(async () => ring())
  await pass()
  expect(lines()[0]).toContain('A sub-agent asks you')
})
