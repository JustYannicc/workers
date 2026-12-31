// @vitest-environment jsdom
import { act, createRef } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { HoldPlace } from './HoldPlace'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const VIEW = 100
const list = createRef<HTMLDivElement>()
let host: HTMLElement
let root: Root

beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
})

/** Ten rows of one height, laid out as a browser would. */
function draw(height: number, active = true) {
  act(() =>
    root.render(
      <div ref={list}>
        <HoldPlace list={list} look={height} active={active}>
          {Array.from({ length: 10 }, (_, index) => (
            <p key={String(index)} data-message-row={index} data-h={height} />
          ))}
        </HoldPlace>
      </div>,
    ),
  )
}
const box = (top: number, height: number) =>
  ({ top, bottom: top + height, height }) as DOMRect
function layOut() {
  const element = list.current as HTMLDivElement
  const height = () =>
    Number(element.querySelector<HTMLElement>('p')?.dataset.h)
  Object.defineProperties(element, {
    clientHeight: { value: VIEW, configurable: true },
    scrollHeight: { get: () => 10 * height(), configurable: true },
  })
  element.getBoundingClientRect = () => box(0, VIEW)
  element.querySelectorAll('p').forEach((row, index) => {
    row.getBoundingClientRect = () =>
      box(index * height() - element.scrollTop, height())
  })
  return element
}

it('keeps the message at the top edge where it is', () => {
  draw(40)
  const element = layOut()
  // The fourth row begins 10 px above the edge.
  element.scrollTop = 130
  draw(90)
  expect(element.scrollTop).toBe(3 * 90 + 10)
  draw(40)
  expect(element.scrollTop).toBe(130)
})

it('leaves a reader at the end to the list, and a list that holds itself', () => {
  draw(40)
  const element = layOut()
  element.scrollTop = 300
  draw(90)
  expect(element.scrollTop).toBe(300)
  element.scrollTop = 200
  draw(40, false)
  expect(element.scrollTop).toBe(200)
})
