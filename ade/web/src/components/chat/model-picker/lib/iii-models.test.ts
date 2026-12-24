import { describe, expect, it } from 'vitest'
import { catalogRowsToModelOptions, parseModelRows } from '@/lib/models-catalog'
import {
  fieldsFromSelections,
  optionDescriptorsOf,
  pickerModels,
  selectionsFromFields,
} from './iii-models'

const read = (row: object) =>
  catalogRowsToModelOptions(
    parseModelRows([{ id: 'm', provider: 'p', display_name: 'M 1', ...row }]),
  )[0]

describe('what can be chosen for a model', () => {
  it('is the list its row carries, whatever is in it', () => {
    const list = [
      {
        id: 'effort',
        label: 'Reasoning',
        type: 'select',
        role: 'reasoning',
        options: [
          { id: 'low', label: 'Low' },
          { id: 'max', label: 'Max', isDefault: true },
        ],
        promptInjectedValues: ['ultrathink'],
      },
      { id: 'ultracode', label: 'Ultracode', type: 'boolean' },
    ]
    const junk = [null, { id: 'x', type: 'slider' }, { type: 'boolean' }]
    expect(
      optionDescriptorsOf(read({ option_descriptors: [...list, ...junk] })),
    ).toEqual(list)
    // An empty list is an answer: nothing can be chosen, whatever older fields say.
    expect(
      optionDescriptorsOf(
        read({ option_descriptors: [], supports_thinking: true }),
      ),
    ).toEqual([])
  })

  it('comes from the older fields where a router sends no list', () => {
    const [effort, fast] = optionDescriptorsOf(
      read({
        supports_thinking: true,
        supports_thinking_off: true,
        reasoning_efforts: [
          { effort: 'max' },
          { effort: 'none' },
          { effort: 'low' },
        ],
        speeds: [{ speed: 'fast', description: 'Twice the price' }],
      }),
    )
    expect(
      effort.type === 'select' && effort.options.map((option) => option.id),
    ).toEqual(['default', 'off', 'low', 'max'])
    expect(fast).toMatchObject({ id: 'fastMode', type: 'boolean' })
    // Where the router says which level the model runs at, Default names it.
    const [named] = optionDescriptorsOf(
      read({ reasoning_efforts: [{ effort: 'xhigh', default: true }] }),
    )
    expect(named.type === 'select' && named.options[0].label).toBe(
      'Default (Extra High)',
    )
    expect(optionDescriptorsOf(read({}))).toEqual([])
  })
})

describe('the picker’s models', () => {
  const providerName = (id: string) => id.toUpperCase()
  const options = catalogRowsToModelOptions(
    parseModelRows([
      { id: 'a', provider: 'api', display_name: 'Claude Opus 4.8' },
      { id: 'b', provider: 'plan', display_name: 'Claude Opus 4.8 (Plan)' },
      { id: 'c', provider: 'api', display_name: 'Claude Old 1', legacy: true },
    ]),
  )

  it('names the provider only where a model comes from two', () => {
    expect(
      pickerModels(options, { providerName }).map(
        ({ name, subProvider, isLegacy }) => [name, subProvider, isLegacy],
      ),
    ).toEqual([
      ['Old 1', undefined, true],
      ['Opus 4.8', 'API', undefined],
      ['Opus 4.8', 'PLAN', undefined],
    ])
  })

  it('keeps the chat’s model while its provider is away, not while it reads', () => {
    const away = { providerName, current: 'gone::gpt-5.5' }
    expect(pickerModels(options, away)[0]).toMatchObject({
      slug: 'gone::gpt-5.5',
      name: 'GPT-5.5',
      isUnavailable: true,
    })
    expect(pickerModels(options, { ...away, loading: true })).toHaveLength(3)
  })
})

describe('a chat’s effort and speed as choices', () => {
  const descriptors = optionDescriptorsOf(
    read({
      reasoning_efforts: [{ effort: 'low' }, { effort: 'max' }],
      speeds: [{ speed: 'fast' }],
    }),
  )

  it('goes there and back', () => {
    const chosen = { thinkingLevel: 'max', speed: 'fast' }
    const selections = selectionsFromFields(descriptors, chosen)
    expect(selections).toEqual([
      { id: 'effort', value: 'max' },
      { id: 'fastMode', value: true },
    ])
    expect(fieldsFromSelections(selections)).toEqual(chosen)
    expect(fieldsFromSelections(undefined)).toEqual({
      thinkingLevel: 'default',
      speed: 'standard',
    })
  })

  it('leaves out a level the model does not have', () => {
    expect(
      selectionsFromFields(descriptors, {
        thinkingLevel: 'xhigh',
        speed: 'standard',
      }),
    ).toEqual([{ id: 'fastMode', value: false }])
  })
})
