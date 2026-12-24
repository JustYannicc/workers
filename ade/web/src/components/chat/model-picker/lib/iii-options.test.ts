import { expect, it } from 'vitest'
import { changedOptions, modelOptionsForSend } from './iii-options'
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
it('finds what a click changed in all the picker writes back', () => {
  const ultracode: ProviderOptionDescriptor = {
    id: 'ultracode',
    label: 'Ultracode',
    type: 'boolean',
  }
  const all = [optionDescriptors[0], ultracode]
  // The level shown is the model's own; nobody chose it, so it stays that way.
  const high = { id: 'effort', value: 'high' }
  const on = { id: 'ultracode', value: true }
  expect(changedOptions(all, [], [high, on])).toEqual([on])
  expect(changedOptions(all, [on], [high, on])).toEqual([])
  const low = { id: 'effort', value: 'low' }
  expect(changedOptions(all, [on], [low, on])).toEqual([low])
})

it('lets an option that shows nothing yet be set to its default', () => {
  const variant: ProviderOptionDescriptor = {
    id: 'variant',
    label: 'Variant',
    type: 'select',
    options: [{ id: 'mid', label: 'Mid', isDefault: true }],
    currentValue: 'mid',
  }
  const mid = { id: 'variant', value: 'mid' }
  expect(changedOptions([variant], [], [mid])).toEqual([mid])
  expect(changedOptions([variant], [mid], [mid])).toEqual([])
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
