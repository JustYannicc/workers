// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { readOwnCss, writeOwnCss } from '@/lib/own-css/own-css'
import { styleKind } from '@/lib/style/style-kind'
import { OwnCssRow } from './OwnCssRow'

// Only a browser reads CSS and knows `@scope`: see e2e/own-css.spec.ts.
vi.mock('@/lib/own-css/own-css', async (original) => ({
  ...(await original<typeof import('@/lib/own-css/own-css')>()),
  canUseOwnCss: () => true,
  checkOwnCss: () => ({ count: 1, leftOut: [] }),
}))
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

let root: Root
let host: HTMLElement
const dirty = vi.fn()
beforeEach(() => {
  host = document.body.appendChild(document.createElement('ul'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => {
    root.unmount()
    styleKind.choose(null)
    writeOwnCss({ on: false, css: '', styles: {} })
  })
  host.remove()
  localStorage.clear()
  dirty.mockClear()
})

const show = () => act(() => root.render(<OwnCssRow onDirtyChange={dirty} />))
const box = () => host.querySelector('textarea') as HTMLTextAreaElement
const counts = () =>
  host.querySelector('[aria-label="When your CSS counts"]')?.textContent
const type = (text: string) =>
  act(() => {
    const set = Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value',
    )?.set
    set?.call(box(), text)
    box().dispatchEvent(new Event('input', { bubbles: true }))
  })
const press = (name: string) =>
  act(() => {
    const button = [...host.querySelectorAll('button')].find(
      ({ textContent }) => textContent === name,
    )
    button?.click()
  })

it('keeps a text for the style that is chosen, and another for the next', () => {
  act(() => styleKind.choose('ade:calm'))
  show()
  expect(counts()).toContain('Only with Calm')
  type('calm {}')
  press('Use it')
  act(() => styleKind.choose('ade:t3-code'))
  expect(counts()).toContain('Only with T3 Code')
  expect(box().value).toBe('')
  act(() => styleKind.choose('ade:calm'))
  expect(box().value).toBe('calm {}')
  expect(readOwnCss()).toEqual({
    on: true,
    css: '',
    styles: { 'ade:calm': 'calm {}' },
  })
})

it('a text not in use yet waits while another style is looked at', () => {
  show()
  type('mine {}')
  expect(dirty).toHaveBeenLastCalledWith(true)
  act(() => styleKind.choose('ade:calm'))
  expect(box().value).toBe('')
  // Settings still ask before they close.
  expect(dirty).toHaveBeenLastCalledWith(true)
  act(() => styleKind.choose(null))
  expect(box().value).toBe('mine {}')
  press('Undo changes')
  expect(box().value).toBe('')
  expect(dirty).toHaveBeenLastCalledWith(false)
})

it('opens with what counts for every style where that is all there is', () => {
  writeOwnCss({ on: true, css: 'all {}' })
  show()
  expect(counts()).toContain('With every style')
  expect(box().value).toBe('all {}')
})
