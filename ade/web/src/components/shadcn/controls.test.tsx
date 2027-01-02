// @vitest-environment jsdom

import { act, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import { Button as ConsoleButton } from '../ui/Button'
import { Avatar, AvatarImage, AvatarFallback } from './avatar'
import { Badge } from './badge'
import { BreadcrumbLink } from './breadcrumb'
import { Item } from './item'
import { Button } from './button'
import { Input } from './input'
import { Progress, ProgressValue } from './progress'
import { ScrollArea } from './scroll-area'
import { renderToStaticMarkup } from 'react-dom/server'
import { Separator } from './separator'

;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const cleanups: Array<() => void> = []
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup()
})

function mount(node: ReactNode) {
  const container = document.createElement('div')
  document.body.appendChild(container)
  const root = createRoot(container)
  act(() => root.render(node))
  cleanups.push(() => {
    act(() => root.unmount())
    container.remove()
  })
  return container
}

it('allows another press while the first click is still pending', () => {
  const onClick = vi.fn(() => new Promise<void>(() => {}))
  const container = mount(<Button onClick={onClick}>Run</Button>)
  const button = container.querySelector('button')!
  act(() => button.click())
  expect(button.hasAttribute('aria-busy')).toBe(false)
  act(() => button.click())
  expect(onClick).toHaveBeenCalledTimes(2)
})

it('keeps only explicitly focusable disabled actions in the tab order', () => {
  const container = mount(
    <>
      <Button disabled>Skip</Button>
      <Button disabled focusableWhenDisabled>Explain</Button>
    </>,
  )
  const [skip, explain] = container.querySelectorAll('button')
  expect(skip.disabled).toBe(true)
  expect(explain.disabled).toBe(false)
  expect(explain.getAttribute('aria-disabled')).toBe('true')
  expect(explain.tabIndex).toBe(0)
})

it('keeps custom slots and the vertical separator styling hook', () => {
  const container = mount(<Separator data-slot="item-separator" orientation="vertical" />)
  expect(container.querySelector('[data-slot="item-separator"][data-vertical][aria-orientation="vertical"]')).toBeTruthy()
})

it('preserves native numeric input values and composed input slots', () => {
  const container = mount(
    <form><Input name="limit" type="number" defaultValue={0} data-slot="input-group-control" /></form>,
  )
  expect(container.querySelector('input')?.dataset.slot).toBe('input-group-control')
  expect(new FormData(container.querySelector('form')!).get('limit')).toBe('0')
})

it('passes slot and variant state to custom renders and composes child handlers', () => {
  const parent = vi.fn()
  const child = vi.fn()
  const container = mount(
    <>
      <Badge variant="outline" render={(attrs, state) => <span {...attrs}>{state.variant}</span>} />
      <Item size="xs" render={(attrs, state) => <div {...attrs}>{state.size}</div>} />
      <BreadcrumbLink render={<a href="/home">Home</a>} />
      <ConsoleButton asChild onClick={parent}>
        <a href="#child" onClick={child}>Link</a>
      </ConsoleButton>
    </>,
  )
  expect(container.querySelector('[data-slot="badge"]')?.textContent).toBe('outline')
  expect(container.querySelector('[data-slot="item"][data-size="xs"]')?.textContent).toBe('xs')
  expect(container.querySelector('a[data-slot="breadcrumb-link"]')?.textContent).toBe('Home')
  act(() => container.querySelector<HTMLElement>('a[data-slot="button"]')!.click())
  expect(child).toHaveBeenCalledOnce()
  expect(parent).toHaveBeenCalledOnce()
})

it('swaps initials for an image and reports the load on AvatarImage', () => {
  const changed = vi.fn()
  const container = mount(
    <Avatar><AvatarImage src="/face.png" alt="Face" onLoadingStatusChange={changed} /><AvatarFallback>AB</AvatarFallback></Avatar>,
  )
  expect(container.textContent).toBe('AB')
  act(() => { container.querySelector('img')!.dispatchEvent(new Event('load')) })
  expect(changed).toHaveBeenLastCalledWith('loaded')
  expect(container.textContent).toBe('')
})

it('keeps formatted progress, accessible labels and indeterminate upload styling', () => {
  const container = mount(
    <>
      <Progress aria-label="Upload" max={4} value={1} getAriaValueText={(_, value) => `${value} files`}>
        <ProgressValue>{(text, value) => `${value} (${text})`}</ProgressValue>
      </Progress>
      <Progress aria-label="Reading" value={null} />
    </>,
  )
  expect(container.textContent).toContain('1 (25%)')
  expect(container.querySelector('[role="progressbar"]')?.getAttribute('aria-valuetext')).toBe('1 files')
  expect(container.querySelector('[data-slot="progress-track"] [data-slot="progress-indicator"][data-indeterminate]')).toBeTruthy()
})

it('keeps the scroll area viewport and vertical track', () => {
  const html = renderToStaticMarkup(<ScrollArea>Notes</ScrollArea>)
  expect(html).toContain('data-slot="scroll-area-viewport"')
  expect(html).toContain('data-slot="scroll-area-scrollbar"')
  expect(html).toContain('data-vertical=""')
})
