// @vitest-environment jsdom
import { act, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import { forgetHostTimeForTests, noteHostTime } from '@/lib/host-clock'
import { AgentElapsed } from './lineage/AgentElapsed'

const HOST = 1_800_000_000_000

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
  forgetHostTimeForTests()
})

it.each([3 * 60_000, 0, -3 * 60_000])(
  'counts a running sub-agent by the host’s clock on a device %i ms off',
  (off) => {
    vi.useFakeTimers()
    vi.setSystemTime(HOST + off)
    noteHostTime(HOST)
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    const node = document.createElement('div')
    const root = createRoot(node)
    const agent = { status: 'running', startedAt: HOST - 20_000, completedAt: null }
    act(() => root.render(createElement(AgentElapsed, { agent })))
    expect(node.textContent).toBe('20s')
    act(() => root.unmount())
  },
)
