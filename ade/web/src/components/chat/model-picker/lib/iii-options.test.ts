import { expect, it, vi } from 'vitest'
import { traitsSelection } from '../traits'
import { modelOptionsForSend, splitOptionChange } from './iii-options'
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
const open = () => {
  const write = vi.fn()
  const traits = traitsSelection({
    instanceId: 'acp-codex',
    model: 'gpt',
    models: [{ slug: 'gpt', name: 'GPT', capabilities: { optionDescriptors } }],
    onModelOptionsChange: (next) =>
      write(splitOptionChange(optionDescriptors, next)),
  })
  return { traits, write }
}

it('hands a changed mode to the agent and never sends it with a turn', () => {
  const { traits, write } = open()
  traits.changeSelect(mode, 'plan')
  expect(write).toHaveBeenCalledWith({
    modelOptions: [{ id: 'effort', value: 'high' }],
    modes: [{ id: 'mode', value: 'plan' }],
  })
})

it('leaves the mode alone when another option changes', () => {
  const { traits, write } = open()
  const effort = traits.primarySelectDescriptor
  if (!effort) throw new Error('no effort')
  traits.changeSelect(effort, 'low')
  expect(write).toHaveBeenCalledWith({
    modelOptions: [{ id: 'effort', value: 'low' }],
    modes: [],
  })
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
