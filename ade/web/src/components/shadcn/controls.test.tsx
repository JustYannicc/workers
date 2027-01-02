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
import { Slider } from './slider'
import { TickSlider } from '../ui/TickSlider'
import { Tabs, TabsList, TabsTrigger, TabsContent } from './tabs'
import { Toggle } from './toggle'
import { ToggleGroup, ToggleGroupItem } from './toggle-group'
import { RadioGroup, RadioGroupItem } from './radio-group'
import { createRef } from 'react'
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

it('submits each range value separately, omitting disabled sliders', () => {
  const container = mount(
    <form>
      <Slider name="range" aria-label="Range" defaultValue={[2, 8]} />
      <Slider name="single" aria-label="One" value={0} />
      <Slider disabled name="skip" aria-label="Off" value={[1, 9]} />
    </form>,
  )
  const fields = new FormData(container.querySelector('form')!)
  expect(fields.getAll('range')).toEqual(['2', '8'])
  expect(fields.get('single')).toBe('0')
  expect(fields.has('skip')).toBe(false)
  expect(container.querySelectorAll('[data-slot="slider-thumb"]')).toHaveLength(5)
})

it('names a tick slider and commits a keyboard step once', () => {
  const change = vi.fn()
  const commit = vi.fn()
  const container = mount(
    <TickSlider label="Limit" value={4} min={1} max={10} valueText={(v) => `${v}k`} onValueChange={change} onValueCommitted={commit} />,
  )
  const thumb = container.querySelector('input[type="range"]')!
  expect(thumb.getAttribute('aria-label')).toBe('Limit')
  expect(thumb.getAttribute('aria-valuetext')).toBe('4k')
  act(() => {
    for (const type of ['keydown', 'keyup']) {
      thumb.dispatchEvent(new KeyboardEvent(type, { key: 'ArrowRight', bubbles: true, cancelable: true }))
    }
  })
  expect(change.mock.calls[0][0]).toBe(5)
  expect(commit).toHaveBeenCalledTimes(1)
  expect(commit.mock.calls[0][0]).toBe(5)
})

it('moves focus without selecting and keeps tab values distinct', () => {
  const change = vi.fn()
  const container = mount(
    <Tabs<string | number> defaultValue="1" onValueChange={change}>
      <TabsList aria-label="Views">
        <TabsTrigger value="1">Text</TabsTrigger>
        <TabsTrigger value={1}>Number</TabsTrigger>
      </TabsList>
      <TabsContent value="1">First</TabsContent>
      <TabsContent value={1}>Second</TabsContent>
    </Tabs>,
  )
  const [first, second] = container.querySelectorAll<HTMLElement>('[role="tab"]')
  act(() => {
    first.focus()
    first.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }))
  })
  expect(document.activeElement).toBe(second)
  expect(first.matches('[data-slot="tabs-trigger"][data-active]')).toBe(true)
  expect(change).not.toHaveBeenCalled()
  act(() => second.click())
  expect(change.mock.calls[0][0]).toBe(1)
  expect(second.hasAttribute('data-active')).toBe(true)
  expect(container.querySelector('[role="tabpanel"][data-selected]')?.textContent).toBe('Second')
})

it('keeps toggle groups list-valued and lets the selected item be released', () => {
  const changed = vi.fn()
  const container = mount(
    <>
      <Toggle defaultPressed>Watch</Toggle>
      <ToggleGroup defaultValue={['one']} orientation="vertical" onValueChange={changed} aria-label="Mode">
        <ToggleGroupItem value="one">One</ToggleGroupItem>
        <ToggleGroupItem value="two">Two</ToggleGroupItem>
      </ToggleGroup>
    </>,
  )
  expect(container.querySelector('[data-slot="toggle"][aria-pressed="true"]')).toBeTruthy()
  const items = container.querySelectorAll<HTMLElement>('[data-vertical] [data-slot="toggle-group-item"]')
  act(() => items[1].click())
  expect(changed.mock.calls[0][0]).toEqual(['two'])
  act(() => items[1].click())
  expect(changed.mock.calls[1][0]).toEqual([])
})

it('submits only a checked, enabled radio and forwards the native input', () => {
  const group = createRef<HTMLInputElement>()
  const second = createRef<HTMLInputElement>()
  const container = mount(
    <form>
      <RadioGroup name="mode" aria-label="Mode" defaultValue="a" inputRef={group}>
        <RadioGroupItem value="a" aria-label="First" />
        <RadioGroupItem value="b" aria-label="Second" inputRef={second} />
      </RadioGroup>
      <RadioGroup aria-label="Off" disabled name="skip" value="off">
        <RadioGroupItem value="off" aria-label="Off" />
      </RadioGroup>
    </form>,
  )
  const form = container.querySelector('form')!
  expect([...new FormData(form)]).toEqual([['mode', 'a']])
  act(() => container.querySelectorAll<HTMLElement>('[role="radio"]')[1].click())
  expect([...new FormData(form)]).toEqual([['mode', 'b']])
  expect(group.current).toBe(second.current)
  expect(second.current?.checked).toBe(true)
})
