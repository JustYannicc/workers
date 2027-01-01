// @vitest-environment jsdom
import { act, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { OWN_FRAMES } from '@/lib/chat-frame'
import { type PanelPlace, useNewWaits, usePanelPlace } from './use-panel-place'

let root: Root
let host: HTMLElement
let resized: (() => void)[] = []
const sizes = { whole: 800, header: 60, footer: 140 }
let place: PanelPlace
let waits = 0

function Chat({ framed = true, ids = [] as string[] }) {
  const body = useRef<HTMLDivElement>(null)
  place = usePanelPlace(OWN_FRAMES[1], body, { phone: false, framed })
  waits = useNewWaits(ids)
  const chat = (
    <div ref={body} data-part="body">
      <footer data-part="footer" />
    </div>
  )
  return framed ? (
    <div className="chat-frame" data-part="whole">
      {chat}
    </div>
  ) : (
    chat
  )
}
const draw = (props: Parameters<typeof Chat>[0] = {}) =>
  act(async () => root.render(<Chat {...props} />))
const part = (element: Element) => (element as HTMLElement).dataset.part

beforeEach(() => {
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true
  Object.assign(sizes, { whole: 800, header: 60, footer: 140 })
  resized = []
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(read: () => void) {
        resized.push(read)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return part(this) === 'whole' ? sizes.whole : 0
    },
  )
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return part(this) === 'footer' ? sizes.footer : 0
    },
  )
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      return { top: part(this) === 'body' ? sizes.header : 0 } as DOMRect
    },
  )
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('gives way when the header or the message box needs the room', async () => {
  await draw()
  expect(place).toMatchObject({ at: 'below', height: 280, box: 140 })
  const grow = (change: Partial<typeof sizes>) =>
    act(async () => {
      Object.assign(sizes, change)
      for (const read of resized) read()
    })
  await grow({ header: 190 })
  expect(place).toMatchObject({ at: 'over', box: 140 })
  // A little more room isn't enough to come back, plenty is.
  await grow({ header: 170 })
  expect(place.at).toBe('over')
  await grow({ header: 60 })
  expect(place.at).toBe('below')
  await grow({ footer: 400 })
  expect(place).toMatchObject({ at: 'over', box: 400 })
})

it('measures a chat that gets its frame later', async () => {
  await draw({ framed: false })
  expect(place.at).toBe('over')
  await draw({ framed: true })
  expect(place.at).toBe('below')
})

it('counts each new thing that waits, and nothing twice', async () => {
  await draw({ ids: [] })
  expect(waits).toBe(0)
  await draw({ ids: ['a'] })
  expect(waits).toBe(1)
  await draw({ ids: ['a'] })
  expect(waits).toBe(1)
  await draw({ ids: ['a', 'b'] })
  expect(waits).toBe(2)
  await draw({ ids: ['b'] })
  expect(waits).toBe(2)
  await draw({ ids: [] })
  await draw({ ids: ['c'] })
  expect(waits).toBe(3)
})
