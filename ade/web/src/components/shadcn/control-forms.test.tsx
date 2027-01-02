// @vitest-environment jsdom

import { act, createRef, useState } from 'react'
import { expect, it, vi } from 'vitest'
import { TickSlider } from '../ui/TickSlider'
import { mount } from './mount-control'
import { RadioGroup, RadioGroupItem } from './radio-group'
import { Slider } from './slider'

it('submits each range value separately, omitting disabled sliders', () => {
  const container = mount(
    <form>
      <Slider name="range" aria-label="Range" defaultValue={[2, 8]} />
      <Slider name="single" aria-label="One" value={0} />
      <Slider disabled name="skip" aria-label="Off" value={[1, 9]} />
    </form>,
  )
  const fields = new FormData(container.querySelectorAll('form')[0])
  expect(fields.getAll('range')).toEqual(['2', '8'])
  expect(fields.get('single')).toBe('0')
  expect(fields.has('skip')).toBe(false)
  expect(container.querySelectorAll('[data-slot="slider-thumb"]')).toHaveLength(
    5,
  )
})

it('names a tick slider and commits a keyboard step once', () => {
  const change = vi.fn()
  const commit = vi.fn()
  function Limit() {
    const [value, setValue] = useState(4)
    return (
      <TickSlider
        label="Limit"
        value={value}
        min={1}
        max={10}
        valueText={(v) => `${v}k`}
        onValueChange={(next) => {
          change(next)
          setValue(next)
        }}
        onValueCommitted={commit}
      />
    )
  }
  const container = mount(<Limit />)
  const thumb = container.querySelectorAll('input[type="range"]')[0]
  expect(thumb.getAttribute('aria-label')).toBe('Limit')
  expect(thumb.getAttribute('aria-valuetext')).toBe('4k')
  for (const type of ['keydown', 'keyup']) {
    act(() => {
      thumb.dispatchEvent(
        new KeyboardEvent(type, {
          key: 'ArrowRight',
          bubbles: true,
          cancelable: true,
        }),
      )
    })
  }
  expect(change.mock.calls[0][0]).toBe(5)
  expect(commit).toHaveBeenCalledTimes(1)
  expect(commit.mock.calls[0][0]).toBe(5)
})

it('submits only a checked, enabled radio and forwards the native input', () => {
  const group = createRef<HTMLInputElement>()
  const second = createRef<HTMLInputElement>()
  const container = mount(
    <form>
      <RadioGroup
        name="mode"
        aria-label="Mode"
        defaultValue="a"
        inputRef={group}
      >
        <RadioGroupItem value="a" aria-label="First" />
        <RadioGroupItem value="b" aria-label="Second" inputRef={second} />
      </RadioGroup>
      <RadioGroup aria-label="Off" disabled name="skip" value="off">
        <RadioGroupItem value="off" aria-label="Off" />
      </RadioGroup>
    </form>,
  )
  const form = container.querySelectorAll('form')[0]
  expect([...new FormData(form)]).toEqual([['mode', 'a']])
  act(() =>
    container.querySelectorAll<HTMLElement>('[role="radio"]')[1].click(),
  )
  expect([...new FormData(form)]).toEqual([['mode', 'b']])
  expect(group.current).toBe(second.current)
  expect(second.current?.checked).toBe(true)
})
