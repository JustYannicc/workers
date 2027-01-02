// @vitest-environment jsdom

import { act } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import { Button as ConsoleButton } from '../ui/Button'
import { Avatar, AvatarFallback, AvatarImage } from './avatar'
import { Badge } from './badge'
import { BreadcrumbLink } from './breadcrumb'
import { Button } from './button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from './collapsible'
import { Input } from './input'
import { Item } from './item'
import { mount } from './mount-control'
import { Progress, ProgressValue } from './progress'
import { ScrollArea } from './scroll-area'
import { Separator } from './separator'
import { Tabs, TabsContent, TabsList, TabsTrigger } from './tabs'
import { Toggle } from './toggle'
import { ToggleGroup, ToggleGroupItem } from './toggle-group'

it('allows another press while the first click is still pending', () => {
  const onClick = vi.fn(() => new Promise<void>(() => {}))
  const container = mount(<Button onClick={onClick}>Run</Button>)
  const button = container.querySelectorAll('button')[0]
  act(() => button.click())
  expect(button.hasAttribute('aria-busy')).toBe(false)
  act(() => button.click())
  expect(onClick).toHaveBeenCalledTimes(2)
})

it('keeps only explicitly focusable disabled actions in the tab order', () => {
  const container = mount(
    <>
      <Button disabled>Skip</Button>
      <Button disabled focusableWhenDisabled>
        Explain
      </Button>
    </>,
  )
  const [skip, explain] = container.querySelectorAll('button')
  expect(skip.disabled).toBe(true)
  expect(explain.disabled).toBe(false)
  expect(explain.getAttribute('aria-disabled')).toBe('true')
  expect(explain.tabIndex).toBe(0)
})

it('keeps custom slots and the vertical separator styling hook', () => {
  const container = mount(
    <Separator data-slot="item-separator" orientation="vertical" />,
  )
  expect(
    container.querySelector(
      '[data-slot="item-separator"][data-vertical][aria-orientation="vertical"]',
    ),
  ).toBeTruthy()
})

it('preserves native numeric input values and composed input slots', () => {
  const container = mount(
    <form>
      <Input
        name="limit"
        type="number"
        defaultValue={0}
        data-slot="input-group-control"
      />
    </form>,
  )
  expect(container.querySelector('input')?.dataset.slot).toBe(
    'input-group-control',
  )
  expect(new FormData(container.querySelectorAll('form')[0]).get('limit')).toBe(
    '0',
  )
})

it('passes slot and variant state to custom renders and composes child handlers', () => {
  const parent = vi.fn()
  const child = vi.fn()
  const container = mount(
    <>
      <Badge
        variant="outline"
        render={(attrs, state) => <span {...attrs}>{state.variant}</span>}
      />
      <Item
        size="xs"
        render={(attrs, state) => <div {...attrs}>{state.size}</div>}
      />
      <BreadcrumbLink render={<a href="/home">Home</a>} />
      <ConsoleButton asChild onClick={parent}>
        <Button onClick={child}>Save</Button>
      </ConsoleButton>
    </>,
  )
  expect(container.querySelector('[data-slot="badge"]')?.textContent).toBe(
    'outline',
  )
  expect(
    container.querySelector('[data-slot="item"][data-size="xs"]')?.textContent,
  ).toBe('xs')
  expect(
    container.querySelector('a[data-slot="breadcrumb-link"]')?.textContent,
  ).toBe('Home')
  act(() => container.querySelector('button')?.click())
  expect(child).toHaveBeenCalledOnce()
  expect(parent).toHaveBeenCalledOnce()
})

it('swaps initials for an image and reports the load on AvatarImage', () => {
  const changed = vi.fn()
  const container = mount(
    <Avatar>
      <AvatarImage src="/face.png" alt="Face" onLoadingStatusChange={changed} />
      <AvatarFallback>AB</AvatarFallback>
    </Avatar>,
  )
  expect(container.textContent).toBe('AB')
  act(() => {
    container.querySelector('img')?.dispatchEvent(new Event('load'))
  })
  expect(changed).toHaveBeenLastCalledWith('loaded')
  expect(container.textContent).toBe('')
})

it('keeps formatted progress, accessible labels and indeterminate upload styling', () => {
  const container = mount(
    <>
      <Progress
        aria-label="Upload"
        max={4}
        value={1}
        getAriaValueText={(_, value) => `${value} files`}
      >
        <ProgressValue>{(text, value) => `${value} (${text})`}</ProgressValue>
      </Progress>
      <Progress aria-label="Reading" value={null} />
    </>,
  )
  expect(container.textContent).toContain('1 (25%)')
  expect(
    container
      .querySelector('[role="progressbar"]')
      ?.getAttribute('aria-valuetext'),
  ).toBe('1 files')
  expect(
    container.querySelector(
      '[data-slot="progress-track"] [data-slot="progress-indicator"][data-indeterminate]',
    ),
  ).toBeTruthy()
})

it('keeps the scroll area viewport and vertical track', () => {
  const html = renderToStaticMarkup(<ScrollArea>Notes</ScrollArea>)
  expect(html).toContain('data-slot="scroll-area-viewport"')
  expect(html).toContain('data-slot="scroll-area-scrollbar"')
  expect(html).toContain('data-vertical=""')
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
  const [first, second] =
    container.querySelectorAll<HTMLElement>('[role="tab"]')
  act(() => {
    first.focus()
    first.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'ArrowRight',
        bubbles: true,
        cancelable: true,
      }),
    )
  })
  expect(document.activeElement).toBe(second)
  expect(first.matches('[data-slot="tabs-trigger"][data-active]')).toBe(true)
  expect(change).not.toHaveBeenCalled()
  act(() => second.click())
  expect(change.mock.calls[0][0]).toBe(1)
  expect(second.hasAttribute('data-active')).toBe(true)
  expect(
    container.querySelector('[role="tabpanel"][data-selected]')?.textContent,
  ).toBe('Second')
})

it('keeps toggle groups list-valued and lets the selected item be released', () => {
  const changed = vi.fn()
  const container = mount(
    <>
      <Toggle defaultPressed>Watch</Toggle>
      <ToggleGroup
        defaultValue={['one']}
        orientation="vertical"
        onValueChange={changed}
        aria-label="Mode"
      >
        <ToggleGroupItem value="one">One</ToggleGroupItem>
        <ToggleGroupItem value="two">Two</ToggleGroupItem>
      </ToggleGroup>
    </>,
  )
  expect(
    container.querySelector('[data-slot="toggle"][aria-pressed="true"]'),
  ).toBeTruthy()
  const items = container.querySelectorAll<HTMLElement>(
    '[data-vertical] [data-slot="toggle-group-item"]',
  )
  act(() => items[1].click())
  expect(changed.mock.calls[0][0]).toEqual(['two'])
  act(() => items[1].click())
  expect(changed.mock.calls[1][0]).toEqual([])
})

it('links a disclosure to its mounted panel and leaves disabled triggers out of Tab', () => {
  const container = mount(
    <>
      <Collapsible data-slot="card">
        <CollapsibleTrigger>Notes</CollapsibleTrigger>
        <CollapsibleContent keepMounted render={<section />}>
          Details
        </CollapsibleContent>
      </Collapsible>
      <Collapsible disabled>
        <CollapsibleTrigger>Off</CollapsibleTrigger>
      </Collapsible>
    </>,
  )
  const [trigger, off] = container.querySelectorAll('button')
  const panel = container.querySelectorAll('section')[0]
  expect(off.disabled).toBe(true)
  expect(panel.hidden).toBe(true)
  act(() => trigger.click())
  expect(trigger.getAttribute('aria-controls')).toBe(panel.id)
  expect(trigger.hasAttribute('data-panel-open')).toBe(true)
  expect(
    container.querySelector(
      '[data-slot="card"] [data-slot="collapsible-content"]',
    ),
  ).toBe(panel)
})
