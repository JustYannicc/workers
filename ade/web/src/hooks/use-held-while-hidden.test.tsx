// @vitest-environment jsdom
import { act, createContext, type ReactNode, useContext, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { DrawnWhileSeen, useHeldWhileHidden } from './use-held-while-hidden'

const Shown = createContext(0)
let hidden = false
let root: Root
let host: HTMLDivElement
let change: (next: number) => void
const noticed = vi.fn()
const draws = vi.fn()

/** As the conversations' provider: it notices every change itself. */
function Provider({ children }: { children: ReactNode }) {
  const [value, setValue] = useState(0)
  change = setValue
  noticed(value)
  return (
    <Shown.Provider value={useHeldWhileHidden(value)}>
      {children}
    </Shown.Provider>
  )
}
function Reader() {
  const value = useContext(Shown)
  draws(value)
  return <span>{value}</span>
}

const set = (next: number) => act(async () => change(next))
const pass = (ms: number) => act(async () => vi.advanceTimersByTime(ms))
const see = (visible: boolean) =>
  act(async () => {
    hidden = !visible
    document.dispatchEvent(new Event('visibilitychange'))
  })

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.useFakeTimers()
  hidden = false
  vi.spyOn(document, 'hidden', 'get').mockImplementation(() => hidden)
  host = document.createElement('div')
  root = createRoot(host)
  await act(async () =>
    root.render(
      <Provider>
        <Reader />
      </Provider>,
    ),
  )
  noticed.mockClear()
  draws.mockClear()
})

afterEach(async () => {
  await act(async () => root.unmount())
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('passes everything on while the window can be seen', async () => {
  for (let i = 1; i <= 5; i += 1) await set(i)
  await pass(60_000)
  expect(draws).toHaveBeenCalledTimes(5)
  expect(host.textContent).toBe('5')
})

it('draws once for many changes in a hidden window, which still notices each', async () => {
  await see(false)
  await pass(10_000)
  for (let i = 1; i <= 20; i += 1) await set(i)
  expect(draws).not.toHaveBeenCalled()
  expect(noticed.mock.calls.map(([value]) => value)).toEqual(
    expect.arrayContaining(Array.from({ length: 20 }, (_, i) => i + 1)),
  )
  await pass(5_000)
  expect(draws).toHaveBeenCalledTimes(1)
  expect(host.textContent).toBe('20')
  // Nothing new: nothing to draw.
  await pass(60_000)
  expect(draws).toHaveBeenCalledTimes(1)
})

it('shows the newest at once when it is looked at again', async () => {
  await see(false)
  await pass(12_000)
  await set(7)
  expect(host.textContent).toBe('0')
  await see(true)
  expect(host.textContent).toBe('7')
  await set(8)
  expect(host.textContent).toBe('8')
})

it('goes on as before in a window that is left for a moment', async () => {
  await see(false)
  await pass(9_000)
  await set(3)
  expect(host.textContent).toBe('3')
  await see(true)
  await pass(30_000)
  await set(4)
  expect(host.textContent).toBe('4')
})

it('leaves what is inside alone, though the parent draws it anew', async () => {
  const inside = vi.fn()
  const Row = ({ n }: { n: number }) => {
    inside(n)
    return <i>{n}</i>
  }
  const Parent = ({ n }: { n: number }) => (
    <DrawnWhileSeen>
      <Row n={n} />
    </DrawnWhileSeen>
  )
  const draw = (n: number) => act(async () => root.render(<Parent n={n} />))
  await draw(1)
  await see(false)
  await pass(10_000)
  inside.mockClear()
  for (let n = 2; n <= 9; n += 1) await draw(n)
  expect(inside).not.toHaveBeenCalled()
  await see(true)
  expect(inside).toHaveBeenLastCalledWith(9)
  expect(host.textContent).toBe('9')
})
