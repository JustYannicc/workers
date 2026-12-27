// @vitest-environment jsdom
// With the switcher off nothing may offer a switch that leads nowhere.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ConnectionNotice } from '@/components/ConnectionNotice'
import {
  ENGINE_LOST_GRACE_MS,
  EngineDisconnectOverlay,
} from '@/components/EngineDisconnectOverlay'
import { EngineIndicator } from '@/components/workspace/EngineIndicator'
import { __setEngineSwitcherForTests } from '@/lib/engine-switcher'
import { getIiiClient, type IIIConnectionState } from '@/lib/iii-client'

vi.mock('@/lib/iii-client', () => ({ getIiiClient: vi.fn() }))
vi.mock('@/lib/backend', () => ({ getDefaultBackend: () => ({ id: 'real' }) }))

let root: Root
let host: HTMLDivElement
let setState: (state: IIIConnectionState) => void

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  host = document.body.appendChild(document.createElement('div'))
  host.id = 'root'
  root = createRoot(host)
  vi.mocked(getIiiClient).mockResolvedValue({
    connection: {
      wsUrl: 'ws://localhost:5173/ws',
      engineUrl: 'ws://127.0.0.1:49134',
    },
    call: vi.fn().mockResolvedValue({ workers: [] }),
    addConnectionStateListener: (listener: typeof setState) => {
      setState = listener
      listener('connecting')
      return () => {}
    },
  } as never)
})

afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  __setEngineSwitcherForTests(null)
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const cases: [string, () => Promise<void>][] = [
  [
    'the header',
    async () => {
      await act(async () => root.render(<EngineIndicator />))
      await act(async () => host.querySelector('button')?.click())
    },
  ],
  [
    'the phone row',
    async () => act(async () => root.render(<EngineIndicator variant="row" />)),
  ],
  [
    'the notice at the start',
    async () => {
      vi.mocked(getIiiClient).mockRejectedValue(new Error('no runtime'))
      await act(async () => root.render(<ConnectionNotice />))
    },
  ],
  [
    'the notice after a drop',
    async () => {
      await act(async () =>
        root.render(<EngineDisconnectOverlay reload={() => {}} />),
      )
      await act(async () => setState('connected'))
      await act(async () => setState('disconnected'))
      await act(async () => vi.advanceTimersByTime(ENGINE_LOST_GRACE_MS))
    },
  ],
]

const offers = () =>
  /switch/i.test(
    [
      document.body.textContent,
      ...[...document.querySelectorAll('[aria-label]')].map((el) =>
        el.getAttribute('aria-label'),
      ),
    ].join(' '),
  )

it.each(cases)('offers no switch in %s when off', async (_name, show) => {
  __setEngineSwitcherForTests(false)
  await show()
  expect(document.body.textContent).toMatch(/engine|49134|connect/i)
  expect(offers()).toBe(false)
})

it.each(cases)('still offers it in %s when on', async (_name, show) => {
  __setEngineSwitcherForTests(true)
  await show()
  expect(offers()).toBe(true)
})
