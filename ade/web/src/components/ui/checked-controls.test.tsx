// @vitest-environment jsdom

import { act, createRef, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { Checkbox as BaseCheckbox } from '@/components/shadcn/checkbox'
import { Checkbox } from './Checkbox'
import { Switch } from './Switch'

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
  const control = container.querySelector<HTMLElement>('[role]')
  if (!control) throw new Error('no control')
  return { container, control }
}

const press = (control: HTMLElement, key: string) => {
  const event = new KeyboardEvent('keydown', {
    key,
    bubbles: true,
    cancelable: true,
  })
  act(() => {
    control.dispatchEvent(event)
  })
  return event
}

describe('what worker pages hold on to', () => {
  it.each([
    ['switch', Switch],
    ['checkbox', Checkbox],
  ] as const)('a %s: the native field through the ref, the new state in the event', (_, Control) => {
    const ref = createRef<HTMLInputElement>()
    const seen = vi.fn()
    const { container, control } = mount(
      <Control
        ref={ref}
        name="sound"
        value="yes"
        aria-label="Sound"
        onChange={(event) => seen(event.currentTarget.checked)}
      />,
    )
    expect(ref.current).toBe(container.querySelector('input[name="sound"]'))
    act(() => control.click())
    act(() => control.click())
    expect(seen.mock.calls).toEqual([[true], [false]])
  })
})

describe('a switch', () => {
  it('turns on Enter and leaves the form alone', () => {
    const submit = vi.fn((event) => event.preventDefault())
    const { control } = mount(
      <form onSubmit={submit}>
        <Switch aria-label="Sound" />
      </form>,
    )
    const event = press(control, 'Enter')
    expect(control.getAttribute('aria-checked')).toBe('true')
    expect(event.defaultPrevented).toBe(true)
    expect(submit).not.toHaveBeenCalled()
  })

  it('stays as it is while disabled or read-only', () => {
    for (const props of [{ disabled: true }, { readOnly: true }]) {
      const { control } = mount(<Switch aria-label="Sound" {...props} />)
      press(control, 'Enter')
      act(() => control.click())
      expect(control.getAttribute('aria-checked')).toBe('false')
    }
  })
})

describe('a half-checked box', () => {
  it.each([
    [false, true],
    [true, false],
  ])('that stands for %s asks for %s when pressed', (checked, next) => {
    const change = vi.fn()
    const { control } = mount(
      <BaseCheckbox
        aria-label="All"
        checked={checked}
        indeterminate
        onCheckedChange={(value) => change(value)}
      />,
    )
    expect(control.getAttribute('aria-checked')).toBe('mixed')
    act(() => control.click())
    expect(change).toHaveBeenCalledWith(next)
  })
})
