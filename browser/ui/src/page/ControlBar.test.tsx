import type { ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { BrowserSessionInfo } from '../lib/browser'
import { ControlBar } from './ControlBar'
import { timeLeft } from './HandoffBar'
import { type Controller, controllerOf } from './useTabControl'

vi.mock('@iii-dev/console-ui', () => ({
  Button: ({ children, disabled }: { children?: ReactNode; disabled?: boolean }) => (
    <button type="button" disabled={disabled}>
      {children}
    </button>
  ),
  StatusPanel: () => null,
}))

const session = (more: Partial<BrowserSessionInfo>): BrowserSessionInfo => ({
  session_id: 'b1',
  url: 'https://a.test/',
  headless: true,
  created_ms: 0,
  last_used_ms: 0,
  console_entries: 0,
  ...more,
})
const hold = (yours: boolean) => ({ since_ms: 1, until_ms: 2, yours })
const bar = (controller: Controller, more: { busy?: boolean; agentWorking?: boolean; away?: boolean; asked?: boolean } = {}) =>
  renderToStaticMarkup(
    <ControlBar
      controller={controller}
      busy={more.busy === true}
      agentWorking={more.agentWorking === true}
      away={more.away === true}
      asked={more.asked === true}
      onTake={() => {}}
      onGiveBack={() => {}}
    />,
  )

describe('who has the tab', () => {
  it('reads it from the tab list', () => {
    expect(controllerOf(session({}))).toBe('none')
    expect(controllerOf(session({ agent_working: false }))).toBe('nobody')
    expect(controllerOf(session({ agent_working: true }))).toBe('agent')
    expect(controllerOf(session({ agent_working: true, hold: hold(true) }))).toBe('you')
    expect(controllerOf(session({ agent_working: false, hold: hold(false) }))).toBe('somebody')
  })

  it('offers what the person can do', () => {
    expect(bar('none')).toBe('')
    expect(bar('agent')).toContain('The agent is working here')
    expect(bar('agent')).toContain('Take control')
    expect(bar('you')).toContain('Give it back')
    // Nobody takes a tab from somebody else.
    expect(bar('somebody')).toContain('Somebody else has control')
    expect(bar('somebody')).not.toContain('<button')
  })

  it('says why it takes a moment, what still runs, and why a click did nothing', () => {
    expect(bar('agent', { busy: true, asked: true })).toContain('step to end')
    // Nobody works there: it wakes a sleeping tab, or gives one back.
    expect(bar('nobody', { busy: true })).toContain('One moment')
    expect(bar('you', { busy: true })).toContain('One moment')
    expect(bar('you', { agentWorking: true })).toContain('last step is still running')
    expect(bar('agent', { asked: true })).toContain('in the middle of a step')
  })

  it('says that a tab went back because nobody looked', () => {
    expect(bar('nobody', { away: true })).toContain('You gave the tab back by being away')
    expect(bar('nobody', { away: true })).toContain('Take control')
    expect(bar('somebody', { away: true })).toContain('Somebody else has control')
  })
})

describe('how long a request waits on', () => {
  it('counts whole minutes, and says nothing when it is over or not told', () => {
    expect(timeLeft(600_000, 0)).toBe('10 minutes left')
    expect(timeLeft(90_000, 0)).toBe('2 minutes left')
    expect(timeLeft(30_000, 0)).toBe('less than a minute left')
    expect(timeLeft(30_000, 30_000)).toBeNull()
    expect(timeLeft(undefined, 0)).toBeNull()
    expect(timeLeft(600_000, null)).toBeNull()
  })
})
