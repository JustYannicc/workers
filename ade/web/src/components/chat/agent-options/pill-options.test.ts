import { expect, it } from 'vitest'
import type { ModelOption } from '@/types/chat'
import { pillOptions, withAgentChoices, withAgentValues } from './pill-options'
import type { AgentOptionsHandle } from './use-agent-options'

const option = (id: string) => ({
  id,
  name: id,
  description: null,
  type: 'boolean' as const,
  permission: false,
  value: false,
  values: [],
})
const handle = (ids: string[], chosen = false): AgentOptionsHandle => ({
  view: {
    rev: 1,
    options: ids.map(option),
    chosen,
    asks: true,
    autoAllow: false,
  },
  error: null,
  refresh: () => {},
  pick: () => {},
  reset: () => {},
})
const model: ModelOption = {
  id: 'one::luna',
  label: 'Luna',
  optionDescriptors: [
    { id: 'mode', label: 'Mode', type: 'select', role: 'mode', options: [] },
    { id: 'fastMode', label: 'Fast', type: 'boolean' },
  ],
}
const ids = (of: AgentOptionsHandle | null) =>
  of?.view.options.map(({ id }) => id)

it('leaves to the picker what the picker shows, and keeps the mode', () => {
  expect(ids(pillOptions(handle(['mode', 'fastMode', 'web']), model))).toEqual([
    'mode',
    'web',
  ])
})

it('goes when nothing is left, but not while there is a pick to reset', () => {
  expect(pillOptions(handle(['fastMode']), model)).toBeNull()
  expect(ids(pillOptions(handle(['fastMode'], true), model))).toEqual([])
})

it('hands the picker what the agent has in this chat', () => {
  const on = handle(['fastMode', 'web'])
  on.view.options[0].value = true
  const other = { ...model, id: 'one::sol' }
  const [luna, sol] = withAgentValues([model, other], model.id, on)
  expect(luna.optionDescriptors?.[1]).toMatchObject({ currentValue: true })
  expect(sol).toBe(other)
  const all = [model]
  expect(withAgentValues(all, model.id, null)).toBe(all)
})

it('knows an option by the model’s name for it', () => {
  const own = handle(['mode', 'fast-mode'])
  const row = (value: boolean | null) => ({
    ...option('fast-mode'),
    type: 'select' as const,
    value: 'on',
    modelOption: { id: 'fastMode', value },
  })
  own.view.options[1] = row(true)
  expect(ids(pillOptions(own, model))).toEqual(['mode'])
  const shown = () =>
    withAgentValues([model], model.id, own)[0].optionDescriptors?.[1]
  expect(shown()).toMatchObject({ currentValue: true })
  // Not known: its own word for it is no value of the model's switch.
  own.view.options[1] = row(null)
  expect(shown()).not.toHaveProperty('currentValue')
})

it('sends what was set in the pill along with a first pick in the picker', () => {
  const offered = [
    ...(model.optionDescriptors ?? []),
    { id: 'web', label: 'Web', type: 'boolean' as const },
    {
      id: 'depth',
      label: 'Depth',
      type: 'select' as const,
      options: [{ id: 'deep', label: 'Deep' }],
    },
  ]
  const own = handle(['mode', 'fastMode', 'web', 'depth', 'gone'], true)
  for (const row of own.view.options) row.value = true
  // A value the model doesn't list, as a mode and an unknown option, is refused.
  own.view.options[3].value = 'shallow'
  const pick = [{ id: 'fastMode', value: false }]
  expect(withAgentChoices(pick, offered, own)).toEqual([
    ...pick,
    { id: 'web', value: true },
  ])
  // Without a record of its own the chat has only the agent's defaults.
  own.view.chosen = false
  expect(withAgentChoices(pick, offered, own)).toEqual(pick)
  expect(withAgentChoices(pick, offered, null)).toEqual(pick)
})

it('stays as it was for a worker that lists no options with its models', () => {
  const all = handle(['mode', 'fastMode'])
  expect(pillOptions(all, { id: 'one::luna', label: 'Luna' })).toBe(all)
  expect(pillOptions(all, undefined)).toBe(all)
})
