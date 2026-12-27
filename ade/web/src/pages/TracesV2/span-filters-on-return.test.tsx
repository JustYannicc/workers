// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Activity, act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useSpanFilterSelection } from '@iii-dev/traces-ui/src/hooks/useSpanFilterSelection'
import {
  TracesProvider,
  type TracesSettingsStore,
  type TracesSettingsValue,
} from '@iii-dev/traces-ui/src/host'

/** What a Traces page out of sight does to filters somebody else changes. */

let stored: TracesSettingsValue
let writes: number
let toggle: (group: string) => void
const settings: TracesSettingsStore = {
  queryKey: ['settings'],
  read: async () => stored,
  update: (change) => {
    writes += 1
    stored = change(stored)
    return stored
  },
  settled: async () => {},
}
const source = {} as Parameters<typeof TracesProvider>[0]['source']

function Page() {
  toggle = useSpanFilterSelection().toggleGroup
  return null
}
const root = createRoot(document.createElement('div'))
const client = new QueryClient()
const show = (shown: boolean) =>
  act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <TracesProvider source={source} settings={settings}>
          <Activity mode={shown ? 'visible' : 'hidden'}>
            <Page />
          </Activity>
        </TracesProvider>
      </QueryClientProvider>,
    )
    await vi.advanceTimersByTimeAsync(20)
  })
const wait = () => act(async () => vi.advanceTimersByTimeAsync(1000))

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  stored = {}
  writes = 0
})
afterEach(async () => {
  await act(async () => root.unmount())
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('saves a toggle once, also one made just before leaving', async () => {
  await show(true)
  await act(async () => toggle('state::get'))
  await wait()
  expect(writes).toBe(1)
  await show(false)
  const newer = { traces: { from: 'another pane' } }
  stored = newer
  await show(true)
  await wait()
  expect(writes).toBe(1)
  expect(stored).toBe(newer)

  await act(async () => toggle('state::set'))
  await show(false)
  expect(writes).toBe(2)
  await show(true)
  await wait()
  expect(writes).toBe(2)
})
