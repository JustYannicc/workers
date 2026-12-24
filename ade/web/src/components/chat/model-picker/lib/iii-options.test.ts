import { expect, it } from 'vitest'
import { modelOptionsForSend, otherOptions } from './iii-options'
import type { ProviderOptionDescriptor } from './types'

const mode = {
  id: 'mode',
  label: 'Mode',
  type: 'select' as const,
  role: 'mode' as const,
  options: [
    { id: 'default', label: 'Ask first' },
    { id: 'plan', label: 'Plan' },
  ],
  currentValue: 'default',
}
const optionDescriptors: ProviderOptionDescriptor[] = [
  {
    id: 'effort',
    label: 'Reasoning',
    type: 'select',
    role: 'reasoning',
    options: [
      { id: 'low', label: 'Low' },
      { id: 'high', label: 'High', isDefault: true },
    ],
  },
  mode,
]
const ultracode: ProviderOptionDescriptor = {
  id: 'ultracode',
  label: 'Ultracode',
  type: 'boolean',
}
const on = { id: 'ultracode', value: true }
const window1m = { id: 'contextWindow', value: '1m' }

it('keeps a change to what the model offers, and leaves effort to its field', () => {
  const next = [{ id: 'effort', value: 'high' }, on]
  expect(otherOptions([ultracode], [], next)).toEqual([on])
  expect(otherOptions([ultracode], [on], next)).toBeNull()
  expect(otherOptions([ultracode], [on], [])).toEqual([])
})

it('keeps what only another model has, for the way back to it', () => {
  expect(otherOptions([ultracode], [window1m], [on])).toEqual([window1m, on])
  expect(otherOptions([], [window1m], [])).toBeNull()
})

it('sends only what the model lists, after a switch from one with Ultracode', () => {
  const chosen = [
    { id: 'effort', value: 'max' },
    { id: 'ultracode', value: true },
    { id: 'contextWindow', value: '1m' },
    { id: 'mode', value: 'plan' },
  ]
  // `max` is no level of this model either: its default goes out.
  expect(modelOptionsForSend(optionDescriptors, chosen)).toEqual([
    { id: 'effort', value: 'high' },
  ])
  expect(modelOptionsForSend([], chosen)).toEqual([])
})

it('sends nothing for a chat where nothing was chosen', () => {
  expect(modelOptionsForSend(optionDescriptors, undefined)).toBeUndefined()
})
