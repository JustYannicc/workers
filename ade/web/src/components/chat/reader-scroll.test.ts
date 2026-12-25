// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { onReaderScroll } from './reader-scroll'

let list: HTMLElement
let stop: () => void
const scrolled = vi.fn()

beforeEach(() => {
  scrolled.mockClear()
  list = document.body.appendChild(document.createElement('section'))
  list.innerHTML = '<p>text</p><textarea></textarea>'
  stop = onReaderScroll(list, scrolled)
})
afterEach(() => {
  stop()
  list.remove()
})

const wheel = (init: WheelEventInit) =>
  list.dispatchEvent(new WheelEvent('wheel', init))
const touch = (type: string, x: number, y: number) =>
  list.dispatchEvent(
    Object.assign(new Event(type), { touches: [{ clientX: x, clientY: y }] }),
  )
const key = (target: Element | null, name: string) =>
  target?.dispatchEvent(
    new KeyboardEvent('keydown', { key: name, bubbles: true }),
  )

describe('a person scrolls the list', () => {
  it('by the wheel, but not sideways over a table', () => {
    wheel({ deltaX: -60, deltaY: -4 })
    wheel({ deltaY: -30, shiftKey: true })
    expect(scrolled).not.toHaveBeenCalled()
    wheel({ deltaX: 2, deltaY: -30 })
    expect(scrolled).toHaveBeenCalledOnce()
  })

  it('by a finger, but not sideways', () => {
    touch('touchstart', 100, 100)
    touch('touchmove', 40, 96)
    expect(scrolled).not.toHaveBeenCalled()
    touch('touchstart', 100, 100)
    touch('touchmove', 98, 60)
    expect(scrolled).toHaveBeenCalledOnce()
  })

  it('by the keys that scroll, but not while typing in it', () => {
    key(list.querySelector('textarea'), 'ArrowUp')
    key(list.querySelector('p'), 'a')
    expect(scrolled).not.toHaveBeenCalled()
    key(list.querySelector('p'), 'PageUp')
    expect(scrolled).toHaveBeenCalledOnce()
  })

  it('by the scroll bar: a scroll while the mouse is held', () => {
    list.dispatchEvent(new Event('scroll'))
    expect(scrolled).not.toHaveBeenCalled()
    list.dispatchEvent(new MouseEvent('mousedown'))
    list.dispatchEvent(new Event('scroll'))
    window.dispatchEvent(new MouseEvent('mouseup'))
    list.dispatchEvent(new Event('scroll'))
    expect(scrolled).toHaveBeenCalledOnce()
  })
})
