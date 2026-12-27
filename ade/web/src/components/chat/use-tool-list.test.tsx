// @vitest-environment jsdom
import { act, useRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { scrollsUpInside, useToolList } from './use-tool-list'

let host: HTMLElement
let root: Root

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  // jsdom lays nothing out: a row is as high as it says, the list as it is cut.
  const px = (element: Element) =>
    Array.from(element.children).reduce(
      (sum, one) => sum + Number((one as HTMLElement).dataset.px ?? 0),
      0,
    )
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(
    function (this: HTMLElement) {
      return Number(this.dataset.px ?? 0)
    },
  )
  vi.spyOn(Element.prototype, 'scrollHeight', 'get').mockImplementation(
    function (this: Element) {
      return px(this)
    },
  )
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockImplementation(
    function (this: Element) {
      const most = Number.parseFloat((this as HTMLElement).style.maxHeight)
      return Math.min(px(this), Number.isNaN(most) ? Infinity : most)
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

function Calls({ rows, target }: { rows: number[]; target?: string }) {
  const ref = useRef<HTMLDivElement>(null)
  const { onScroll } = useToolList(ref, target ?? null)
  return (
    <div ref={ref} data-list="" onScroll={onScroll}>
      {rows.map((px, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the rows only grow in number.
        <div key={index} data-px={px} data-message-row={`c${index}`} />
      ))}
    </div>
  )
}
const show = (rows: number[], target?: string) =>
  act(() => root.render(<Calls rows={rows} target={target} />))
const list = () => host.querySelector('[data-list]') as HTMLElement
const lines = (count: number) => Array.from({ length: count }, () => 28)
const isCut = () => list().scrollHeight > list().clientHeight

it('grows to about ten lines, and gives two more rather than a bar', () => {
  show(lines(10))
  expect(isCut()).toBe(false)
  show(lines(12))
  expect(isCut()).toBe(false)
  show(lines(13))
  expect(isCut()).toBe(true)
  expect(list().clientHeight).toBe(288)
})

it('adds the height of what is opened in it', () => {
  show([...lines(12), 28, 428])
  // Thirteen other lines are cut; the opened one costs none of them.
  expect(list().clientHeight).toBe(288 + 400)
})

it('stays at its end while calls arrive, unless somebody scrolled up', () => {
  // jsdom keeps any number: the browser stops at the end.
  show(lines(20))
  expect(list().scrollTop).toBe(20 * 28)
  list().scrollTop = 20 * 28 - 288
  show(lines(21))
  expect(list().scrollTop).toBe(21 * 28)
  list().scrollTop = 40
  act(() => list().dispatchEvent(new Event('scroll', { bubbles: true })))
  expect(list().hasAttribute('data-more-above')).toBe(true)
  expect(list().hasAttribute('data-more-below')).toBe(true)
  show(lines(22))
  expect(list().scrollTop).toBe(40)
})

it('shows a call somebody is taken to', () => {
  show(lines(40))
  list().scrollTop = 0
  act(() => list().dispatchEvent(new Event('scroll', { bubbles: true })))
  const row = list().children[30] as HTMLElement
  row.getBoundingClientRect = () => ({ top: 30 * 28 }) as DOMRect
  show(lines(40), 'c30')
  expect(list().scrollTop).toBe(30 * 28 - (288 - 28) / 2)
})

it('takes the wheel up only while it has something above', () => {
  const chat = document.createElement('section')
  chat.innerHTML = '<div style="overflow-y: auto"><p>a call</p></div>'
  document.body.append(chat)
  const inner = chat.firstElementChild as HTMLElement
  const call = inner.firstElementChild
  expect(scrollsUpInside(call, chat)).toBe(false)
  inner.scrollTop = 10
  expect(scrollsUpInside(call, chat)).toBe(true)
  // The chat's own offset says nothing about it.
  inner.scrollTop = 0
  chat.scrollTop = 500
  expect(scrollsUpInside(call, chat)).toBe(false)
  chat.remove()
})
