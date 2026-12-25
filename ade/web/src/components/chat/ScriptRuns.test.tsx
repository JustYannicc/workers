// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'

vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => Promise.reject(new Error('no engine in tests')),
}))

import { holdMessage, holdOn } from '@/lib/held-message'
import {
  type ScriptRun,
  scriptRunsOf,
  seedScriptRunsForTests,
} from '@/lib/script-runs'
import type { Conversation } from '@/types/chat'
import { ScriptRuns } from './ScriptRuns'

const run: ScriptRun = {
  jobId: 'j',
  chatId: 'c',
  scriptId: 'check',
  name: 'Check',
  state: 'running',
  startedAtMs: 0,
}
let root: Root
let host: HTMLDivElement
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers({ now: 65_000 })
  sessionStorage.clear()
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  seedScriptRunsForTests([])
  vi.useRealTimers()
  vi.unstubAllGlobals()
})
const show = (over: Partial<ScriptRun>, onHeldMessage?: () => void) =>
  act(async () => {
    seedScriptRunsForTests([{ ...run, ...over }])
    root.render(
      <TooltipProvider>
        <ScriptRuns chatId="c" onHeldMessage={onHeldMessage} />
      </TooltipProvider>,
    )
  })
const tray = () => host.querySelector('[data-script-runs]')?.textContent ?? null
const press = (label: string) =>
  act(async () =>
    host.querySelector<HTMLElement>(`[aria-label="${label}"]`)?.click(),
  )

it('shows a running script with its clock, and a finished one for a minute', async () => {
  await show({})
  expect(tray()).toBe('Check is running1:05')
  expect(host.querySelector('[aria-label="Stop Check"]')).toBeTruthy()
  await show({ state: 'finished', durationMs: 90_000, endedAtMs: 65_000 })
  expect(tray()).toBe('Check finished in 2 min')
  await act(async () => vi.advanceTimersByTime(61_000))
  expect(tray()).toBeNull()
})

it('keeps a failed script with its last lines until it is dismissed', async () => {
  await show({
    state: 'failed',
    durationMs: 12_000,
    exitCode: 2,
    output: '\u001b[31mred\u001b[0m',
    cut: true,
  })
  await act(async () => vi.advanceTimersByTime(600_000))
  expect(tray()).toContain('Check failed after 12 s with exit code 2')
  expect(tray()).toContain('its last lines are missing')
  expect(host.querySelector('[data-script-output]')?.textContent).toBe('red')
  await press('Dismiss Check')
  expect(tray()).toBeNull()
  expect(scriptRunsOf('c')).toEqual([])
})

it('says that nobody knows how a lost script ended', async () => {
  await show({ state: 'lost' })
  expect(tray()).toContain("it isn't known how Check ended")
})

it('gives back the message a reload kept from going out, once', async () => {
  holdMessage({ id: 'c' } as Conversation, 'Go', [])
  holdOn('c')
  const back = vi.fn()
  await show({}, back)
  expect(back).toHaveBeenCalledExactlyOnceWith({
    text: 'Go',
    attachments: [],
    unsure: false,
  })
  expect(sessionStorage).toHaveLength(0)
})
