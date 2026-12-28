// @vitest-environment jsdom

import { useSpanFilterSelection } from '@iii-dev/traces-ui/src/hooks/useSpanFilterSelection'
import {
  TracesProvider,
  type TracesSettingsStore,
  type TracesSettingsValue,
} from '@iii-dev/traces-ui/src/host'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { Activity, act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

/** What a Traces page out of sight does to filters somebody else changes. */

let stored: TracesSettingsValue
let writes: number
let toggle: (group: string) => void
let hidden: ReadonlySet<string>
const settings: TracesSettingsStore = {
  queryKey: ['settings'],
  read: async () => stored,
  update: (change) => {
    writes += 1
    stored = change(stored)
    client.setQueryData(['settings'], stored)
    return stored
  },
  settled: async () => {},
}
const source = {} as Parameters<typeof TracesProvider>[0]['source']

function Page() {
  const filters = useSpanFilterSelection()
  toggle = filters.toggleGroup
  hidden = filters.hiddenGroups
  return null
}
const lastSeen = <Page />
let page = () => <Page />
let root: Root
let client: QueryClient
const show = async (shown: boolean, store = settings) => {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <TracesProvider source={source} settings={store}>
          <Activity mode={shown ? 'visible' : 'hidden'}>{page()}</Activity>
        </TracesProvider>
      </QueryClientProvider>,
    ),
  )
  // The page reads its settings once it is drawn.
  await act(async () => vi.advanceTimersByTimeAsync(20))
}
const wait = () => act(async () => vi.advanceTimersByTimeAsync(1000))

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  stored = {}
  writes = 0
  page = () => <Page />
  root = createRoot(document.createElement('div'))
  client = new QueryClient()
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

it.each([
  ['is drawn again', () => <Page />],
  // Traces behind another tab of its pane shows what it last drew.
  ['is not', () => lastSeen],
])('shows what another pane chose meanwhile, when it %s', async (_, draw) => {
  page = draw
  await show(true)
  await act(async () => toggle('state::get'))
  await wait()
  const mine = stored
  await show(false)
  // The other pane took it back and hid another one.
  stored = JSON.parse(
    JSON.stringify(mine).replaceAll('state::get', 'state::set'),
  )
  client.setQueryData(['settings'], stored)
  await show(true)
  expect([...hidden]).toEqual(['state::set'])
  await act(async () => toggle('state::list'))
  await wait()
  expect(JSON.stringify(stored)).toContain('state::set')
})

it('keeps a toggle whose save is still on its way on return', async () => {
  let saved = () => {}
  const slow: TracesSettingsStore = {
    ...settings,
    update: (change) => change(stored),
    settled: () =>
      new Promise((resolve) => {
        saved = resolve
      }),
  }
  await show(true, slow)
  await act(async () => toggle('state::get'))
  await show(false, slow)
  await show(true, slow)
  expect([...hidden]).toEqual(['state::get'])
  await act(async () => saved())
  expect([...hidden]).toEqual(['state::get'])
})
