// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import { PanelBelow } from './PanelBelow'

let root: Root
let host: HTMLElement
const draw = (more: Partial<Parameters<typeof PanelBelow>[0]> = {}) =>
  act(() =>
    root.render(
      <TooltipProvider>
        <PanelBelow
          height={280}
          header={<h2>Context</h2>}
          expandRequest={0}
          collapseRequest={0}
          {...more}
        >
          <input aria-label="typed" />
        </PanelBelow>
      </TooltipProvider>,
    ),
  )
const folded = () =>
  host.querySelector('aside')?.hasAttribute('data-collapsed') ?? null
const button = (name: string) =>
  host.querySelector<HTMLElement>(`button[aria-label="${name}"]`)

beforeEach(() => {
  ;(globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT = true
  localStorage.clear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
})

it('folds to its header, keeps what is typed in it, and remembers', () => {
  draw()
  const field = host.querySelector('input') as HTMLInputElement
  field.value = 'half a thought'
  act(() => button('Hide context pane')?.click())
  expect(folded()).toBe(true)
  expect(field.closest('[hidden]')).not.toBeNull()
  expect(host.textContent).toContain('Context')
  act(() => button('Show context pane')?.click())
  expect(folded()).toBe(false)
  expect(host.querySelector('input')?.value).toBe('half a thought')
  act(() => button('Hide context pane')?.click())
  act(() => root.unmount())
  root = createRoot(host)
  draw()
  expect(folded()).toBe(true)
})

it('follows the header’s button, remembers that too, and hands on the caret', () => {
  draw()
  host.querySelector('input')?.focus()
  draw({ collapseRequest: 1 })
  expect(folded()).toBe(true)
  expect(document.activeElement).toBe(button('Show context pane'))
  act(() => root.unmount())
  root = createRoot(host)
  draw()
  expect(folded()).toBe(true)
  draw({ expandRequest: 1 })
  expect(folded()).toBe(false)
})
